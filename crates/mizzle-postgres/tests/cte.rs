//! CTEs, run on Postgres. Setup and isolation are described in
//! `common/mod.rs`.

mod common;

use common::{connect, postgres_error};
use mizzle::Cte;
use mizzle::prelude::*;
use mizzle_postgres::tokio_postgres::error::SqlState;

#[derive(Debug, PartialEq, Table)]
#[table(name = "customers")]
struct Customer {
    id: i32,
    name: String,
    order_count: i64,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "orders")]
struct Order {
    id: i32,
    customer_id: i32,
    total: i64,
}

/// What a customer has ordered.
#[derive(Debug, PartialEq, Table)]
#[table(subquery, name = "customer_totals")]
struct CustomerTotal {
    customer_id: i32,
    orders: i64,
    largest: Option<i64>,
}

const ORDERS: &str = "
    create temporary table customers (
        id integer not null,
        name text not null,
        order_count bigint not null default 0
    );
    create temporary table orders (
        id integer not null,
        customer_id integer not null,
        total bigint not null
    );
    insert into customers values (1, 'John'), (2, 'Jane'), (3, 'Ann');
    insert into orders values (1, 1, 100), (2, 1, 300), (3, 2, 200);
";

/// The orders over `total`, summed up for each customer.
fn totals_over(total: i64) -> Cte {
    select((orders.customer_id, count(), max(orders.total)))
        .from(orders)
        .where_(gt(orders.total, total))
        .group_by(orders.customer_id)
        .as_cte(customer_totals)
}

// The parameters of the CTE come before the ones of the query after it.
#[tokio::test]
async fn rows_of_a_cte_decode_into_its_struct() {
    let db = connect(ORDERS).await;

    let rows = db
        .with([totals_over(100)])
        .select(())
        .from(cte(customer_totals))
        .where_(lt(customer_totals.largest, Some(300)))
        .limit(5)
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [CustomerTotal {
            customer_id: 2,
            orders: 1,
            largest: Some(200),
        }]
    );
}

#[tokio::test]
async fn a_left_joined_cte_reads_as_an_option() {
    let db = connect(ORDERS).await;

    let rows = db
        .with([totals_over(0)])
        .select((customers.name, customer_totals.orders))
        .from(customers)
        .left_join(
            cte(customer_totals),
            eq(customer_totals.customer_id, customers.id),
        )
        .order_by(customers.id)
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [
            ("John".to_owned(), Some(2)),
            ("Jane".to_owned(), Some(1)),
            ("Ann".to_owned(), None),
        ]
    );
}

#[tokio::test]
async fn an_update_reads_a_cte_in_from() {
    let db = connect(ORDERS).await;

    let updated = db
        .with([totals_over(0)])
        .update(customers)
        .from(cte(customer_totals))
        .set(customers.order_count, customer_totals.orders)
        .where_(eq(customer_totals.customer_id, customers.id))
        .await
        .unwrap();

    assert_eq!(updated, 2);
    let counts = db
        .select((customers.order_count,))
        .from(customers)
        .order_by(customers.id)
        .all()
        .await
        .unwrap();
    assert_eq!(counts, [(2,), (1,), (0,)]);
}

struct Other;

impl Alias for Other {
    const NAME: &'static str = "other";
}

// Two reads of one CTE in one FROM need two names: the second is a subquery.
#[tokio::test]
async fn a_cte_joins_itself_through_a_subquery() {
    let db = connect(ORDERS).await;
    let other = customer_totals.alias::<Other>();

    let more_orders = db
        .with([totals_over(0)])
        .select((customer_totals.customer_id, other.customer_id))
        .from(cte(customer_totals))
        .inner_join(
            select(()).from(cte(customer_totals)).as_(other),
            gt(customer_totals.orders, other.orders),
        )
        .all()
        .await
        .unwrap();

    assert_eq!(more_orders, [(1, 2)]);
}

struct SameName;

impl Alias for SameName {
    const NAME: &'static str = "orders";
}

// The trap that the docs of `as_cte` name.
#[tokio::test]
async fn a_cte_hides_the_table_of_its_name() {
    let db = connect(ORDERS).await;
    let first_order = db
        .select(())
        .from(orders)
        .where_(eq(orders.id, 1))
        .as_cte(orders.cte_alias::<SameName>());

    let ids = db
        .with([first_order])
        .select((orders.id,))
        .from(orders)
        .all()
        .await
        .unwrap();

    assert_eq!(ids, [(1,)]);
}

#[tokio::test]
async fn a_cte_that_the_query_did_not_get_is_an_error() {
    let db = connect(ORDERS).await;

    let error = db
        .select(())
        .from(cte(customer_totals))
        .all()
        .await
        .unwrap_err();

    let error = postgres_error(error);
    assert_eq!(error.code(), Some(&SqlState::UNDEFINED_TABLE));
}

// Only a write is refused beside a CTE that got an empty condition. A `sql!`
// query that reads a column named like one is not a write.
#[tokio::test]
async fn a_sql_read_beside_an_unfiltered_cte_runs() {
    let db = connect(ORDERS).await;
    let every_total = select((orders.customer_id, count(), max(orders.total)))
        .from(orders)
        .where_(and([]))
        .group_by(orders.customer_id)
        .as_cte(customer_totals);
    let other = customers.cte_alias::<Other>();
    let first = sql!(
        "select *, now() as last_update from {} order by {} limit {}",
        customers,
        customers.id,
        1_i64
    );

    let rows = db
        .with([every_total, first.as_cte(other)])
        .select((other.id,))
        .from(cte(customer_totals))
        .inner_join(cte(other), eq(other.id, customer_totals.customer_id))
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [(1,)]);
}

// Nothing compares the text with the struct before the query runs.
#[tokio::test]
async fn a_sql_query_without_the_columns_of_its_cte_is_an_error() {
    let db = connect(ORDERS).await;
    let ids = sql!("select id as customer_id from {}", customers).as_cte(customer_totals);

    let error = db
        .with([ids])
        .select(())
        .from(cte(customer_totals))
        .all()
        .await
        .unwrap_err();

    let error = postgres_error(error);
    assert_eq!(error.code(), Some(&SqlState::UNDEFINED_COLUMN));
}
