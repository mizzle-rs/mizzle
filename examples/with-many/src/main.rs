//! Reads each order once, with the list of its lines, in one query.
//! Run it with `mise run db:up` and `mise exec -- cargo run -p with-many`.
//!
//! It reads `DATABASE_URL`, which `mise.toml` sets for the test Postgres.

use mizzle::prelude::*;
use mizzle_postgres::Database;
use mizzle_postgres::deadpool_postgres::{Manager, Pool};
use mizzle_postgres::tokio_postgres::NoTls;

#[derive(Debug, Table)]
#[table(name = "orders")]
struct Order {
    #[column(primary_key)]
    id: i64,
    customer: String,
}

#[derive(Debug, Table)]
#[table(name = "lines")]
struct Line {
    #[column(primary_key)]
    id: i64,
    order_id: i64,
    product: String,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = std::env::var("DATABASE_URL")?.parse()?;
    let db = Database::new(Pool::builder(Manager::new(config, NoTls)).build()?);

    let tx = db.begin().await?;
    tx.execute(sql!(
        "create temporary table orders (id bigint primary key, customer text not null)"
    ))
    .await?;
    tx.execute(sql!(
        "create temporary table lines (id bigint primary key, order_id bigint not null, product text not null)"
    ))
    .await?;
    // Without it, Postgres reads the whole table for the lines of each order.
    tx.execute(sql!("create index on lines (order_id)")).await?;

    let new_orders = [(1, "Ada"), (2, "Grace")].map(|(id, customer)| Order {
        id,
        customer: customer.to_owned(),
    });
    let new_lines = [(1, 1, "pen"), (2, 1, "paper")].map(|(id, order_id, product)| Line {
        id,
        order_id,
        product: product.to_owned(),
    });
    tx.insert(orders).values(&new_orders).await?;
    tx.insert(lines).values(&new_lines).await?;

    // An order without lines has an empty list.
    let with_lines: Vec<(Order, Vec<Line>)> = tx
        .select(())
        .from(orders)
        .with_many(lines, eq(lines.order_id, orders.id))
        .order_by(orders.id)
        .all()
        .await?;
    for (order, its_lines) in &with_lines {
        println!("{order:?} has {its_lines:?}");
    }

    // A select in place of the table chooses the columns and the order of the list.
    let products = select((lines.id, lines.product))
        .from(lines)
        .order_by(lines.product);
    let with_products = tx
        .select((orders.id, orders.customer))
        .from(orders)
        .with_many(products, eq(lines.order_id, orders.id))
        .order_by(orders.id)
        .all()
        .await?;
    for ((id, customer), its_products) in with_products {
        println!("Order {id} of {customer} has {its_products:?}");
    }

    // Undoes everything, so the example leaves nothing in the database.
    tx.rollback().await?;
    Ok(())
}
