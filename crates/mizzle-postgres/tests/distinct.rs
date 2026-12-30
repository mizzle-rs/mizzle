//! `distinct on`, run on Postgres: which row of each group it keeps, and the
//! mistakes that are left to Postgres. Setup and isolation are described in
//! `common/mod.rs`.

mod common;

use common::connect;
use mizzle::prelude::*;
use mizzle_postgres::Error;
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
    status: String,
}

const ORDERS: &str = "
    create temporary table customers (id integer not null, name text not null);
    create temporary table orders (
        id integer not null,
        customer_id integer not null,
        status text not null
    );
    insert into customers values (1, 'John'), (2, 'Jane'), (3, 'Ann');
    insert into orders values
        (10, 1, 'placed'), (11, 2, 'placed'), (12, 1, 'shipped'), (13, 2, 'lost');
";

fn order(id: i32, customer_id: i32, status: &str) -> Order {
    Order {
        id,
        customer_id,
        status: status.to_owned(),
    }
}

/// The error code, when Postgres is what refused the query.
fn error_code<T>(result: Result<T, Error>) -> Option<SqlState> {
    match result {
        Err(Error::Postgres(error)) => error.code().cloned(),
        _ => None,
    }
}

#[tokio::test]
async fn distinct_on_keeps_the_first_row_in_sort_order() {
    let db = connect(ORDERS).await;

    let newest_per_customer = db
        .select(())
        .from(orders)
        .distinct_on(orders.customer_id)
        .order_by((orders.customer_id, desc(orders.id)))
        .all()
        .await
        .unwrap();

    assert_eq!(
        newest_per_customer,
        [order(12, 1, "shipped"), order(13, 2, "lost")]
    );
}

#[tokio::test]
async fn distinct_on_a_joined_table() {
    let db = connect(ORDERS).await;

    let newest_per_customer = db
        .select((customers.name, orders.id))
        .from(customers)
        .left_join(orders, eq(orders.customer_id, customers.id))
        .distinct_on(customers.name)
        .order_by((customers.name, desc(orders.id)))
        .all()
        .await
        .unwrap();

    assert_eq!(
        newest_per_customer,
        [("Ann", None), ("Jane", Some(13)), ("John", Some(12))]
            .map(|(name, id)| (name.to_owned(), id))
    );
}

#[tokio::test]
async fn postgres_rejects_another_sort_key_first() {
    let db = connect(ORDERS).await;

    let result = db
        .select(())
        .from(orders)
        .distinct_on(orders.customer_id)
        .order_by(desc(orders.id))
        .all()
        .await;

    assert_eq!(error_code(result), Some(SqlState::INVALID_COLUMN_REFERENCE));
}

/// The same value in `distinct on` and in `order by` becomes two parameters,
/// `$1` and `$2`, which Postgres does not take as equal.
#[tokio::test]
async fn postgres_rejects_a_key_with_a_parameter_in_order_by() {
    let db = connect(ORDERS).await;
    let remainder = || sql!(i32, "{} % {}", orders.id, 2);

    let result = db
        .select(())
        .from(orders)
        .distinct_on(remainder())
        .order_by(remainder())
        .all()
        .await;

    assert_eq!(error_code(result), Some(SqlState::INVALID_COLUMN_REFERENCE));
}

#[tokio::test]
async fn postgres_rejects_distinct_on_without_a_key() {
    let db = connect(ORDERS).await;

    let result = db.select(()).from(orders).distinct_on(and([])).all().await;

    assert_eq!(error_code(result), Some(SqlState::SYNTAX_ERROR));
}
