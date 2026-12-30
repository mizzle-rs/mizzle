//! Subqueries in `from` and in joins, run on Postgres. Setup and isolation are
//! described in `common/mod.rs`.

mod common;

use common::{connect, postgres_error};
use mizzle::ColumnList;
use mizzle::prelude::*;
use mizzle_postgres::Database;
use mizzle_postgres::tokio_postgres::error::SqlState;

#[derive(Debug, PartialEq, Table)]
#[table(name = "customers")]
struct Customer {
    id: i32,
    name: String,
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
    create temporary table customers (id integer not null, name text not null);
    create temporary table orders (
        id integer not null,
        customer_id integer not null,
        total bigint not null
    );
    insert into customers values (1, 'John'), (2, 'Jane'), (3, 'Ann');
    insert into orders values (1, 1, 100), (2, 1, 300), (3, 2, 200);
";

/// The orders over `total`, summed up for each customer.
fn totals_over(total: i64) -> Subquery<CustomerTotalTable> {
    select((orders.customer_id, count(), max(orders.total)))
        .from(orders)
        .where_(gt(orders.total, total))
        .group_by(orders.customer_id)
        .as_(customer_totals)
}

#[tokio::test]
async fn rows_of_a_subquery_decode_into_its_struct() {
    let db = connect(ORDERS).await;

    let rows = db
        .select(())
        .from(totals_over(0))
        .where_(gte(customer_totals.orders, 1))
        .order_by(desc(customer_totals.orders))
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [
            CustomerTotal {
                customer_id: 1,
                orders: 2,
                largest: Some(300),
            },
            CustomerTotal {
                customer_id: 2,
                orders: 1,
                largest: Some(200),
            },
        ]
    );
}

/// Every customer with the totals of their orders over 150, or without any.
fn customers_with_totals<C: ColumnList>(
    db: &Database,
    columns: C,
) -> Select<(CustomerTable, Option<CustomerTotalTable>), &Database, C> {
    db.select(columns)
        .from(customers)
        .left_join(
            totals_over(150),
            eq(customer_totals.customer_id, customers.id),
        )
        .order_by(customers.id)
}

#[tokio::test]
async fn a_left_joined_subquery_reads_as_an_option() {
    let db = connect(ORDERS).await;
    let rows = customers_with_totals(&db, ()).all().await.unwrap();
    let total_of = |row: &(Customer, Option<CustomerTotal>)| row.1.as_ref().map(|t| t.orders);
    assert_eq!(
        rows.iter().map(total_of).collect::<Vec<_>>(),
        [Some(1), Some(1), None]
    );

    let listed = customers_with_totals(&db, (customers.name, customer_totals.largest))
        .all()
        .await
        .unwrap();
    assert_eq!(
        listed,
        [
            ("John".to_owned(), Some(300)),
            ("Jane".to_owned(), Some(200)),
            ("Ann".to_owned(), None),
        ]
    );
}

struct Newest;

impl Alias for Newest {
    const NAME: &'static str = "newest";
}

#[tokio::test]
async fn an_alias_names_the_whole_rows_of_a_table() {
    let db = connect(ORDERS).await;
    let newest = orders.alias::<Newest>();
    let two_newest = db
        .select(())
        .from(orders)
        .order_by(desc(orders.id))
        .limit(2);

    let rows = db
        .select((customers.name, newest))
        .from(two_newest.as_(newest))
        .inner_join(customers, eq(customers.id, newest.customer_id))
        .order_by(newest.id)
        .all()
        .await
        .unwrap();

    let order = |id, customer_id, total| Order {
        id,
        customer_id,
        total,
    };
    assert_eq!(
        rows,
        [
            ("John".to_owned(), order(2, 1, 300)),
            ("Jane".to_owned(), order(3, 2, 200)),
        ]
    );
}

/// One column that is called differently in `customers`.
#[derive(Debug, PartialEq, Table)]
#[table(subquery, name = "buyers")]
struct Buyer {
    customer_id: i32,
}

// `"customer_id"` without its table would be the column of `orders`, the outer
// query, and every order would match.
#[tokio::test]
async fn a_column_without_the_name_of_its_field_is_an_error() {
    let db = connect(ORDERS).await;
    let is_ann = || eq(customers.name, "Ann");
    let orders_of = |buyer: Subquery<BuyerTable>| {
        db.select(()).from(orders).where_(in_array(
            orders.customer_id,
            select((buyers.customer_id,)).from(buyer),
        ))
    };

    let unnamed = select((customers.id,)).from(customers).where_(is_ann());
    let error = orders_of(unnamed.as_(buyers)).all().await.unwrap_err();
    let error = postgres_error(error);
    assert_eq!(error.code(), Some(&SqlState::UNDEFINED_COLUMN));

    let named = select((customers.id.as_("customer_id"),))
        .from(customers)
        .where_(is_ann());
    assert_eq!(orders_of(named.as_(buyers)).all().await.unwrap(), []);
}
