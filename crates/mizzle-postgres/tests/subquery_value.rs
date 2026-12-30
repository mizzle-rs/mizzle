//! A subquery as one value, run on Postgres. Setup and isolation are described
//! in `common/mod.rs`.

mod common;

use common::{connect, postgres_error};
use mizzle::prelude::*;
use mizzle_postgres::tokio_postgres::error::SqlState;

#[derive(Debug, PartialEq, Table)]
#[table(name = "customers")]
struct Customer {
    id: i32,
    name: String,
    best_order_cents: Option<i64>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "orders")]
struct Order {
    id: i32,
    customer_id: i32,
    cents: i64,
}

// John has two orders, Jane one and Ann none.
const ORDERS: &str = "
    create temporary table customers (
        id integer not null,
        name text not null,
        best_order_cents bigint
    );
    create temporary table orders (
        id integer not null,
        customer_id integer not null,
        cents bigint not null
    );
    insert into customers values (1, 'John'), (2, 'Jane'), (3, 'Ann');
    insert into orders values (4, 1, 100), (5, 1, 300), (6, 2, 200);
";

#[tokio::test]
async fn a_subquery_without_a_row_reads_as_none() {
    let db = connect(ORDERS).await;
    let newest_order = db
        .select((orders.id,))
        .from(orders)
        .correlated_with(customers)
        .where_(eq(orders.customer_id, customers.id))
        .order_by(desc(orders.id))
        .limit(1);

    let rows = db
        .select((customers.id, newest_order.as_value()))
        .from(customers)
        .order_by(customers.id)
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [(1, Some(5)), (2, Some(6)), (3, None)]);
}

#[tokio::test]
async fn customers_sorted_by_their_number_of_orders() {
    let db = connect(ORDERS).await;
    let order_count = db
        .count(orders)
        .correlated_with(customers)
        .where_(eq(orders.customer_id, customers.id))
        .as_value()
        .as_("order_count");

    let rows: Vec<(String, i64)> = db
        .select((customers.name, order_count.clone()))
        .from(customers)
        .order_by(desc(order_count))
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [
            ("John".to_owned(), 2),
            ("Jane".to_owned(), 1),
            ("Ann".to_owned(), 0),
        ]
    );
}

#[tokio::test]
async fn a_comparison_with_a_subquery() {
    let db = connect(ORDERS).await;
    let highest = db.select((max(orders.cents),)).from(orders);

    let ids = db.select((orders.id,)).from(orders);
    let most_expensive = ids.where_(eq(orders.cents, highest)).all().await.unwrap();

    assert_eq!(most_expensive, [(5,)]);
}

#[tokio::test]
async fn a_comparison_with_a_subquery_without_a_row_matches_nothing() {
    let db = connect(ORDERS).await;
    let missing = db
        .select((orders.cents,))
        .from(orders)
        .where_(eq(orders.id, 99));

    let rows = db
        .select(())
        .from(orders)
        .where_(ne(orders.cents, missing))
        .all()
        .await
        .unwrap();

    assert_eq!(rows, []);
}

#[tokio::test]
async fn a_subquery_with_several_rows_is_an_error() {
    let db = connect(ORDERS).await;
    let prices = db.select((orders.cents,)).from(orders);

    let error = db
        .select((prices.as_value(),))
        .from(customers)
        .all()
        .await
        .unwrap_err();

    let error = postgres_error(error);
    assert_eq!(error.code(), Some(&SqlState::CARDINALITY_VIOLATION));
}

#[tokio::test]
async fn an_update_writes_the_value_of_each_row() {
    let db = connect(ORDERS).await;
    let best = db
        .select((max(orders.cents),))
        .from(orders)
        .correlated_with(customers)
        .where_(eq(orders.customer_id, customers.id));

    db.update(customers)
        .set(customers.best_order_cents, best.as_value())
        .await
        .unwrap();

    let rows = db
        .select((customers.best_order_cents,))
        .from(customers)
        .order_by(customers.id)
        .all()
        .await
        .unwrap();
    assert_eq!(rows, [(Some(300),), (Some(200),), (None,)]);
}

// `customers.id` without its table would be the `id` of the order, and every count 0.
#[tokio::test]
async fn a_subquery_written_by_hand_reads_the_outer_row() {
    let db = connect(ORDERS).await;
    let order_count = || {
        sql!(
            i64,
            "(select count(*) from orders where customer_id = {})",
            customers.id
        )
    };

    let mut selected = db
        .select((customers.id, order_count()))
        .from(customers)
        .all()
        .await
        .unwrap();
    selected.sort_unstable();
    assert_eq!(selected, [(1, 2), (2, 1), (3, 0)]);

    let mut returned = db
        .update(customers)
        .set(customers.best_order_cents, None)
        .returning_columns((customers.id, order_count()))
        .await
        .unwrap();
    returned.sort_unstable();
    assert_eq!(returned, selected);
}
