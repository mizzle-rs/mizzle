//! Lateral joins, run on Postgres. Setup and isolation are described in
//! `common/mod.rs`.

mod common;

use common::connect;
use mizzle::prelude::*;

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

#[derive(Debug, PartialEq, Table)]
#[table(name = "order_lines")]
struct Line {
    order_id: i32,
    quantity: i32,
}

#[derive(Debug, PartialEq, Table)]
#[table(subquery, name = "quantities")]
struct Quantity {
    total: Option<i64>,
}

#[derive(Debug, PartialEq, Table)]
#[table(subquery, name = "line_counts")]
struct LineCount {
    customer_id: Option<i32>,
    lines: i64,
}

struct Newest;

impl Alias for Newest {
    const NAME: &'static str = "newest";
}

const ORDERS: &str = "
    create temporary table customers (id integer not null, name text not null);
    create temporary table orders (id integer not null, customer_id integer not null);
    create temporary table order_lines (order_id integer not null, quantity integer not null);
    insert into customers values (1, 'John'), (2, 'Jane'), (3, 'Ann');
    insert into orders values (1, 1), (2, 1), (3, 1), (4, 2);
    insert into order_lines values (2, 5), (3, 1), (3, 2);
";

fn customer(id: i32, name: &str) -> Customer {
    Customer {
        id,
        name: name.to_owned(),
    }
}

fn order(id: i32, customer_id: i32) -> Order {
    Order { id, customer_id }
}

// The limit counts for each customer, which a plain join cannot do.
#[tokio::test]
async fn the_newest_two_orders_of_each_customer() {
    let db = connect(ORDERS).await;
    let newest = orders.alias::<Newest>();

    let two_orders = select(())
        .from(orders)
        .correlated_with(customers)
        .where_(eq(orders.customer_id, customers.id))
        .order_by(desc(orders.id))
        .limit(2);
    let rows = db
        .select(())
        .from(customers)
        .left_join_lateral(two_orders.as_(newest), sql!("true"))
        .order_by((customers.id, desc(newest.id)))
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [
            (customer(1, "John"), Some(order(3, 1))),
            (customer(1, "John"), Some(order(2, 1))),
            (customer(2, "Jane"), Some(order(4, 2))),
            (customer(3, "Ann"), None),
        ]
    );
}

#[tokio::test]
async fn a_lateral_join_reads_an_earlier_lateral_join() {
    let db = connect(ORDERS).await;
    let newest = orders.alias::<Newest>();

    let newest_order = select(())
        .from(orders)
        .correlated_with(customers)
        .where_(eq(orders.customer_id, customers.id))
        .order_by(desc(orders.id))
        .limit(1);
    let lines_of_newest = select((sum(order_lines.quantity),))
        .from(order_lines)
        .correlated_with(newest)
        .where_(eq(order_lines.order_id, newest.id));
    let rows = db
        .select((customers.name, newest.id, quantities.total))
        .from(customers)
        .inner_join_lateral(newest_order.as_(newest), sql!("true"))
        .cross_join_lateral(lines_of_newest.as_(quantities))
        .order_by(customers.id)
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [
            ("John".to_owned(), 3, Some(3)),
            ("Jane".to_owned(), 4, None)
        ]
    );
}

// Ann has no order, so the subquery runs for a row whose `orders` columns are `NULL`,
// and `count(*)` returns a row for it all the same.
#[tokio::test]
async fn a_listed_column_of_an_outer_table_without_a_row_is_none() {
    let db = connect(ORDERS).await;

    let lines_of_order = select((orders.customer_id, count()))
        .from(order_lines)
        .correlated_with(orders)
        .where_(eq(order_lines.order_id, orders.id));
    let rows = db
        .select((customers.name, line_counts))
        .from(customers)
        .left_join(orders, eq(orders.customer_id, customers.id))
        .cross_join_lateral(lines_of_order.as_(line_counts))
        .where_(gte(customers.id, 2))
        .order_by(customers.id)
        .all()
        .await
        .unwrap();

    let line_count = |customer_id, lines| LineCount { customer_id, lines };
    assert_eq!(
        rows,
        [
            ("Jane".to_owned(), line_count(Some(2), 0)),
            ("Ann".to_owned(), line_count(None, 0)),
        ]
    );
}
