//! `union`, `intersect`, `except` and their `all` forms, run on Postgres. Setup
//! and isolation are described in `common/mod.rs`.

mod common;

use common::{connect, postgres_error};
use mizzle::prelude::*;
use mizzle::{Combined, QueryError};
use mizzle_postgres::tokio_postgres::error::SqlState;
use mizzle_postgres::{Database, Error};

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
}

/// How many orders a customer has, zero included.
#[derive(Debug, PartialEq, Table)]
#[table(subquery, name = "order_counts")]
struct OrderCount {
    customer_id: i32,
    orders: i64,
}

const ORDERS: &str = "
    create temporary table customers (id integer not null, name text not null);
    create temporary table orders (id integer not null, customer_id integer not null);
    insert into customers values (1, 'John'), (2, 'Jane'), (3, 'Ann');
    insert into orders values (1, 1), (2, 1), (3, 2), (4, 9);
";

type CustomerIds<'a, T> = Select<T, &'a Database, (Column<T, i32>,)>;

fn customer_ids(db: &Database) -> CustomerIds<'_, CustomerTable> {
    db.select((customers.id,)).from(customers)
}

fn buyer_ids(db: &Database) -> CustomerIds<'_, OrderTable> {
    db.select((orders.customer_id,)).from(orders)
}

/// The ids that a query returns, sorted, because no operator keeps an order.
#[expect(clippy::unwrap_used, reason = "a failed query fails the test loudly")]
async fn sorted(query: Select<CustomerTable, &Database, Combined<(i32,)>>) -> Vec<i32> {
    let rows = query.order_by(customers.id).all().await.unwrap();
    rows.into_iter().map(|(id,)| id).collect()
}

#[tokio::test]
async fn each_operator_combines_the_rows_of_both_sides() {
    let db = connect(ORDERS).await;
    let all = || customer_ids(&db);
    let buyers = || buyer_ids(&db);

    assert_eq!(sorted(all().union(buyers())).await, [1, 2, 3, 9]);
    assert_eq!(
        sorted(all().union_all(buyers())).await,
        [1, 1, 1, 2, 2, 3, 9]
    );
    assert_eq!(sorted(all().intersect(buyers())).await, [1, 2]);
    assert_eq!(sorted(all().except(buyers())).await, [3]);

    // The `all` forms count how often a row is on each side.
    let twice = || all().union_all(all());
    assert_eq!(sorted(twice().intersect_all(buyers())).await, [1, 1, 2]);
    assert_eq!(sorted(twice().except_all(buyers())).await, [2, 3, 3]);
}

#[tokio::test]
async fn one_and_optional_count_the_combined_rows() {
    let db = connect(ORDERS).await;
    let without_orders = || customer_ids(&db).except(buyer_ids(&db));

    assert_eq!(without_orders().one().await.unwrap(), (3,));
    let none = without_orders().except(customer_ids(&db));
    assert_eq!(none.optional().await.unwrap(), None);
    let several = customer_ids(&db).union(buyer_ids(&db)).one().await;
    assert!(matches!(
        several,
        Err(Error::Query(QueryError::TooManyRows { count: 4 }))
    ));
}

// `count()` has no name of its own, and Postgres takes the names of the first
// side.
#[tokio::test]
async fn a_union_decodes_as_a_subquery_and_as_a_cte() {
    let db = connect(ORDERS).await;
    let counted = select((orders.customer_id, count()))
        .from(orders)
        .group_by(orders.customer_id);
    let without = select((customers.id, sql!(i64, "0::bigint")))
        .from(customers)
        .where_(not_in_array(
            customers.id,
            select((orders.customer_id,)).from(orders),
        ));
    let counts = counted.union_all(without);
    let expected = || {
        [(1, 2), (2, 1), (3, 0), (9, 1)].map(|(customer_id, count)| OrderCount {
            customer_id,
            orders: count,
        })
    };

    let rows = db
        .select(())
        .from(counts.clone().as_(order_counts))
        .order_by(order_counts.customer_id)
        .all()
        .await
        .unwrap();
    assert_eq!(rows, expected());

    let rows = db
        .with([counts.as_cte(order_counts)])
        .select(())
        .from(cte(order_counts))
        .order_by(order_counts.customer_id)
        .all()
        .await
        .unwrap();
    assert_eq!(rows, expected());
}

#[tokio::test]
async fn conditions_take_a_combined_subquery() {
    let db = connect(ORDERS).await;
    let without_orders = customer_ids(&db).except(buyer_ids(&db));
    let names = db
        .select((customers.name,))
        .from(customers)
        .where_(in_array(customers.id, without_orders))
        .all()
        .await
        .unwrap();
    assert_eq!(names, [("Ann".to_owned(),)]);
}

// Postgres cannot tell which rows of a combined result to lock.
#[tokio::test]
async fn a_locked_side_is_an_error() {
    let db = connect(ORDERS).await;
    let error = customer_ids(&db)
        .for_(RowLock::update())
        .union(buyer_ids(&db))
        .all()
        .await
        .unwrap_err();
    let error = postgres_error(error);
    assert_eq!(error.code(), Some(&SqlState::FEATURE_NOT_SUPPORTED));
}
