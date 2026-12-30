//! The migrations of the service: up to date with the schema, and run by
//! `main.rs`. Setup is in `common/mod.rs`.

#![expect(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

mod common;

use std::process::Command;

use common::{MIGRATIONS, at_minute, create_empty_database, open_database};
use mizzle::prelude::*;
use mizzle_postgres::tokio_postgres::error::SqlState;
use mizzle_postgres::{Database, migrate};
use rct_orders::domain::{Order, OrderId, orders};
use rct_orders_service::schema::{outbox, schema};

/// Fails when a table changed and nobody ran `examples/migrations.rs`.
#[test]
fn migrations_match_the_schema() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");

    if let Err(error) = mizzle_kit::check(&schema(), folder) {
        panic!("{error}");
    }
}

/// The second start finds nothing to migrate and keeps the rows.
#[tokio::test]
async fn the_service_creates_its_tables_when_it_starts() {
    let url = create_empty_database("startup").await;
    let order = Order::new(OrderId::new(1), at_minute(0));

    start_service(&url);
    let db = open_database(&url);
    db.insert(orders).values(&order).await.unwrap();
    start_service(&url);

    let stored = db.select(()).from(orders).all().await.unwrap();
    assert_eq!(stored, [order]);
}

/// A consumer may remember the number of an event that the outbox no longer has.
#[tokio::test]
async fn the_identity_column_does_not_repeat_the_number_of_an_old_event() {
    let url = create_empty_database("outbox_identity").await;
    let db = open_database(&url);
    let create_orders = &MIGRATIONS[..1];
    migrate(&db, create_orders).await.unwrap();
    add_event(&db, "first").await;
    add_event(&db, "second").await;
    db.delete(outbox).await.unwrap();

    start_service(&url);
    add_event(&db, "third").await;

    let event = db
        .select((outbox.id, outbox.event))
        .from(outbox)
        .one()
        .await
        .unwrap();
    assert_eq!(event, (3, "third".to_owned()));
}

/// A `bigserial` would accept the number, and a later event would get it again.
#[tokio::test]
async fn an_event_cannot_choose_its_number() {
    let url = create_empty_database("outbox_number").await;
    start_service(&url);
    let db = open_database(&url);

    let insert = sql!("insert into {} values (7, 'order_cancelled', 1)", outbox);
    let error = db.execute(insert).await.unwrap_err();

    let mizzle_postgres::Error::Postgres(error) = error else {
        panic!("{error:?}");
    };
    assert_eq!(error.code(), Some(&SqlState::GENERATED_ALWAYS));
}

async fn add_event(db: &Database, event: &str) {
    let row = PartialRow::new(outbox)
        .set(outbox.event, event)
        .set(outbox.order_id, OrderId::new(1));
    db.insert(outbox).values(&row).await.unwrap();
}

fn start_service(database_url: &str) {
    let output = Command::new(env!("CARGO_BIN_EXE_rct-orders-service"))
        .env("DATABASE_URL", database_url)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}
