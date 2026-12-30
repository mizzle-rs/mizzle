//! Shared setup for the Postgres tests.
//!
//! With [`connect`], each test has a pool of one connection and creates temporary
//! tables, which live only in that connection, so tests run in parallel without
//! sharing state. A test that needs other settings builds its pool from
//! [`test_config`] and [`pool_builder`]. Needs the database from `mise run db:up`
//! and `DATABASE_URL` from `mise.toml`.

use mizzle::DecodeError;
use mizzle_postgres::deadpool_postgres::{Manager, Pool, PoolBuilder};
use mizzle_postgres::tokio_postgres::{Config, NoTls};
use mizzle_postgres::{Database, Error, PostgresError};

/// The connection settings of the test database.
#[expect(clippy::expect_used, reason = "test setup fails the test loudly")]
pub fn test_config() -> Config {
    std::env::var("DATABASE_URL")
        .expect("DATABASE_URL is set in mise.toml: run tests through `mise run test`")
        .parse()
        .expect("DATABASE_URL is a valid URL")
}

/// A pool that connects with `config`, to finish with its size and timeouts.
pub fn pool_builder(config: Config) -> PoolBuilder {
    Pool::builder(Manager::new(config, NoTls))
}

/// Connects to the test database and runs `setup`, usually temporary tables
/// and their rows.
#[allow(dead_code, reason = "not every test file uses it")]
#[expect(clippy::expect_used, reason = "test setup fails the test loudly")]
pub async fn connect(setup: &str) -> Database {
    let pool = pool_builder(test_config())
        .max_size(1)
        .build()
        .expect("the pool settings are valid");
    let client = pool
        .get()
        .await
        .expect("cannot connect: start Postgres with `mise run db:up`");
    client.batch_execute(setup).await.expect("setup SQL runs");
    Database::new(pool)
}

/// The error of a query that failed in Postgres, or in tokio-postgres before it
/// was sent.
#[track_caller]
#[allow(dead_code, reason = "not every test file uses it")]
#[expect(clippy::panic, reason = "another error fails the test loudly")]
pub fn postgres_error(error: Error) -> PostgresError {
    match error {
        Error::Postgres(error) => error,
        other => panic!("expected a Postgres error, got {other:?}"),
    }
}

/// Checks that a query failed as [`postgres_error`] says, and that the message
/// contains `cause`.
#[track_caller]
#[allow(dead_code, reason = "not every test file uses it")]
pub fn assert_postgres_error(error: Error, cause: &str) {
    let message = postgres_error(error).to_string();
    assert!(message.contains(cause), "{message}");
}

/// The error of a row that did not decode.
#[track_caller]
#[allow(dead_code, reason = "not every test file uses it")]
#[expect(clippy::panic, reason = "another error fails the test loudly")]
pub fn decode_error(error: Error) -> DecodeError {
    match error {
        Error::Decode(error) => error,
        other => panic!("expected a decode error, got {other:?}"),
    }
}
