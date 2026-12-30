//! Shared setup for the Postgres tests.
//!
//! The use cases commit, and the table's schema name is fixed, so tests
//! cannot share a database. Each one gets its own, named after the test. It
//! stays behind for a look after a failure, and the next run replaces it.
//! Needs the database from `mise run db:up` and `DATABASE_URL` from
//! `mise.toml`.

#![expect(clippy::expect_used, reason = "test setup fails the test loudly")]
#![allow(dead_code, reason = "not every test file uses every helper")]

use jiff::Timestamp;
pub use migrations::MIGRATIONS;
use mizzle_postgres::deadpool_postgres::{Manager, Pool};
use mizzle_postgres::tokio_postgres::NoTls;
use mizzle_postgres::{Database, migrate};

#[path = "../../migrations/mod.rs"]
mod migrations;

/// Creates the database `rct_orders_<test_name>` with the service's tables, as
/// `main.rs` does.
pub async fn create_database(test_name: &str) -> Database {
    let db = open_database(&create_empty_database(test_name).await);
    migrate(&db, MIGRATIONS).await.expect("the migrations run");
    db
}

/// Creates the database `rct_orders_<test_name>` without tables, and returns its URL.
pub async fn create_empty_database(test_name: &str) -> String {
    let url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL is set in mise.toml: run tests through `mise run test`");
    let name = format!("rct_orders_{test_name}");
    // Postgres would cut off a longer name, and two tests could then share it.
    assert!(name.len() <= 63, "`{name}` is too long for a database name");

    let client = open_pool(&url)
        .get()
        .await
        .expect("cannot connect: start Postgres with `mise run db:up`");
    // Two calls, because `create database` cannot share a message with
    // another statement.
    for sql in [
        format!("drop database if exists {name} with (force)"),
        format!("create database {name}"),
    ] {
        client.batch_execute(&sql).await.expect("setup SQL runs");
    }

    let (server, _database) = url.rsplit_once('/').expect("DATABASE_URL names a database");
    format!("{server}/{name}")
}

/// Opens a pool on the database at `url`.
pub fn open_database(url: &str) -> Database {
    Database::new(open_pool(url))
}

fn open_pool(url: &str) -> Pool {
    let config = url.parse().expect("DATABASE_URL is a valid URL");
    Pool::builder(Manager::new(config, NoTls))
        .max_size(4)
        .build()
        .expect("the pool settings are valid")
}

/// Ten o'clock and `minutes`, on the day the tests take place.
pub fn at_minute(minutes: i64) -> Timestamp {
    let ten: Timestamp = "2026-01-01T10:00:00Z".parse().expect("a valid timestamp");
    ten + jiff::SignedDuration::from_mins(minutes)
}
