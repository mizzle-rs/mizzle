//! Views on Postgres, beside Drizzle's own cases in `common_pt1.rs` and
//! `common_pt2.rs`. Setup and isolation are described in `common/mod.rs`.

mod common;

use common::connect;
use mizzle::prelude::*;

#[derive(Debug, PartialEq, Table)]
#[table(name = "customers")]
struct Customer {
    #[column(primary_key)]
    id: i32,
    spent_cents: i64,
}

#[derive(Debug, PartialEq, Table)]
#[table(view, name = "order_totals")]
struct OrderTotal {
    customer_id: i32,
    total_cents: i64,
}

const SETUP: &str = "
    create temporary table customers (id integer primary key, spent_cents bigint not null);
    create temporary table orders (customer_id integer not null, cents bigint not null);
    create temporary view order_totals as
        select customer_id, sum(cents)::bigint as total_cents from orders group by customer_id;
    insert into customers values (1, 0), (2, 0), (3, 7);
    insert into orders values (1, 100), (1, 50), (2, 30);
";

#[tokio::test]
async fn count_of_a_view() {
    let db = connect(SETUP).await;

    assert_eq!(db.count(order_totals).await.unwrap(), 2);
    let large = db
        .count(order_totals)
        .where_(gt(order_totals.total_cents, 100));
    assert_eq!(large.await.unwrap(), 1);
}

#[tokio::test]
async fn update_from_a_view() {
    let db = connect(SETUP).await;

    let updated = db
        .update(customers)
        .from(order_totals)
        .set(customers.spent_cents, order_totals.total_cents)
        .where_(eq(customers.id, order_totals.customer_id))
        .await
        .unwrap();

    assert_eq!(updated, 2);
    let rows = db
        .select((customers.id, customers.spent_cents))
        .from(customers)
        .order_by(customers.id)
        .all()
        .await
        .unwrap();
    assert_eq!(rows, [(1, 150), (2, 30), (3, 7)]);
}
