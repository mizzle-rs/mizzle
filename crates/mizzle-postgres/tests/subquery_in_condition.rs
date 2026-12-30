//! Subqueries in conditions, run on Postgres. Setup and isolation are
//! described in `common/mod.rs`.

mod common;

use common::{connect, postgres_error};
use mizzle::prelude::*;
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
    customer_id: Option<i32>,
    status: String,
}

// The ids of orders and customers overlap, so a column that Postgres reads
// from the wrong table changes the result.
const ORDERS: &str = "
    create temporary table customers (id integer not null, name text not null);
    create temporary table orders (
        id integer not null,
        customer_id integer,
        status text not null
    );
    insert into customers values (1, 'John'), (2, 'Jane'), (3, 'Ann');
    insert into orders values (2, 1, 'placed'), (3, 1, 'lost'), (4, 2, 'placed');
";

/// Whether the customer of the outer query has an order with this status.
fn has_order(status: &str) -> Condition<CustomerTable> {
    exists(
        select(())
            .from(orders)
            .correlated_with(customers)
            .where_(and([
                eq(orders.customer_id, customers.id),
                eq(orders.status, status),
            ])),
    )
}

#[tokio::test]
async fn exists_and_not_exists_look_at_each_outer_row() {
    let db = connect(ORDERS).await;
    let names = || {
        db.select((customers.name,))
            .from(customers)
            .order_by(customers.id)
    };

    let with_lost_order = names().where_(has_order("lost")).all().await.unwrap();
    assert_eq!(with_lost_order, [("John".to_owned(),)]);

    let without_order = names()
        .where_(not_exists(
            db.select(())
                .from(orders)
                .correlated_with(customers)
                .where_(eq(orders.customer_id, customers.id)),
        ))
        .all()
        .await
        .unwrap();
    assert_eq!(without_order, [("Ann".to_owned(),)]);
}

#[tokio::test]
async fn in_array_of_a_subquery() {
    let db = connect(ORDERS).await;
    let buyers = db
        .select((orders.customer_id,))
        .from(orders)
        .where_(eq(orders.status, "placed"));

    let ids = db
        .select((customers.id,))
        .from(customers)
        .order_by(customers.id);
    let placed = ids
        .clone()
        .where_(in_array(customers.id, buyers.clone()))
        .all()
        .await
        .unwrap();
    assert_eq!(placed, [(1,), (2,)]);

    let not_placed = ids
        .where_(not_in_array(customers.id, buyers))
        .all()
        .await
        .unwrap();
    assert_eq!(not_placed, [(3,)]);
}

// The trap that the docs of `not_in_array` name.
#[tokio::test]
async fn not_in_array_of_a_subquery_with_a_null_matches_nothing() {
    let db = connect(ORDERS).await;
    db.insert(orders)
        .values(&Order {
            id: 5,
            customer_id: None,
            status: "placed".to_owned(),
        })
        .await
        .unwrap();

    let buyers = db.select((orders.customer_id,)).from(orders);
    let rows = db
        .select(())
        .from(customers)
        .where_(not_in_array(customers.id, buyers))
        .all()
        .await
        .unwrap();

    assert_eq!(rows, []);
}

#[tokio::test]
async fn a_listed_condition_reads_the_outer_row() {
    let db = connect(ORDERS).await;

    let rows: Vec<(i32, bool)> = db
        .select((customers.id, has_order("lost")))
        .from(customers)
        .order_by(customers.id)
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [(1, true), (2, false), (3, false)]);
}

#[tokio::test]
async fn a_listed_outer_column_reads_the_outer_row() {
    let db = connect(ORDERS).await;

    // With `orders.id` in the list, customer 1 would not match: its orders
    // have the ids 2 and 3.
    let own_id = db
        .select((customers.id,))
        .from(orders)
        .correlated_with(customers)
        .where_(eq(orders.customer_id, customers.id));
    let rows = db
        .select((customers.id,))
        .from(customers)
        .where_(in_array(customers.id, own_id))
        .order_by(customers.id)
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [(1,), (2,)]);
}

#[tokio::test]
async fn update_and_delete_only_the_rows_a_subquery_matches() {
    let db = connect(ORDERS).await;

    let renamed = db
        .update(customers)
        .set(customers.name, "Lost")
        .where_(has_order("lost"))
        .returning_columns((customers.id,))
        .await
        .unwrap();
    assert_eq!(renamed, [(1,)]);

    let deleted = db
        .delete(customers)
        .where_(not(has_order("placed")))
        .await
        .unwrap();
    assert_eq!(deleted, 1);
    assert_eq!(db.count(customers).await.unwrap(), 2);
}

// Without the table name, Postgres would read `members.user_id` and delete everyone.
#[tokio::test]
async fn a_subquery_never_reads_a_missing_column_from_the_outer_table() {
    #[derive(Debug, Table)]
    #[table(name = "members")]
    struct Member {
        user_id: i32,
    }
    #[derive(Debug, Table)]
    #[table(name = "purchases")]
    struct Purchase {
        user_id: i32,
    }
    let db = connect(
        "create temporary table members (user_id integer);
         insert into members values (1), (2);
         create temporary table purchases (customer_id integer);
         insert into purchases values (1);",
    )
    .await;

    let buyers = select((purchases.user_id,)).from(purchases);
    let query = db.delete(members).where_(in_array(members.user_id, buyers));
    let error = postgres_error(query.await.unwrap_err());
    assert_eq!(error.code(), Some(&SqlState::UNDEFINED_COLUMN));
}
