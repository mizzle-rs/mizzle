//! Runs mizzle queries on PostgreSQL through tokio-postgres.
//!
//! Wrap a [`deadpool_postgres::Pool`] in a [`Database`]. Queries started from
//! it decode rows into your structs. A select runs with `all`, `one`, `optional`
//! or `stream`, every other query when awaited. A [`Transaction`] runs the same
//! queries, and saves all of their writes or none. [`migrate()`] creates and changes
//! the tables when the service starts.
//!
//! ```no_run
//! use mizzle::prelude::*;
//! use mizzle_postgres::Database;
//! use mizzle_postgres::deadpool_postgres::{Manager, Pool};
//! use mizzle_postgres::tokio_postgres::NoTls;
//!
//! #[derive(Debug, Table)]
//! #[table(name = "users")]
//! struct User {
//!     id: i32,
//!     name: String,
//! }
//!
//! #[tokio::main(flavor = "current_thread")]
//! async fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let manager = Manager::new("postgres://localhost/app".parse()?, NoTls);
//!     let db = Database::new(Pool::builder(manager).max_size(16).build()?);
//!
//!     let johns: Vec<User> = db.select(()).from(users).where_(eq(users.name, "John")).all().await?;
//!     println!("{johns:?}");
//!     Ok(())
//! }
//! ```
//!
//! # TLS
//!
//! `NoTls` sends everything unencrypted, also the rows and the parameters. For
//! TLS, give [`Manager::new`](deadpool_postgres::Manager::new) a connector in its
//! place, such as `MakeRustlsConnect` of the crate `tokio-postgres-rustls`. The
//! program in `examples/tls` of the repository does this, and checks the
//! certificate of the server.
//!
//! Also set `config.ssl_mode(SslMode::Require)`, or write `sslmode=require` in the
//! URL. Without it, a server that offers no TLS gets an unencrypted connection,
//! without an error. The connector checks the certificate, not this setting:
//! tokio-postgres refuses a URL with `sslmode=verify-full` or `sslrootcert`.
//!
//! # Tracing
//!
//! With the feature `tracing`, each query is a [`tracing`] span, and so are
//! `begin`, `commit`, `rollback` and the savepoints of a nested transaction.
//! The span has the level `INFO`, the target `mizzle_postgres` and the name
//! `postgresql`. It lasts from the call to the last row, with the wait for a
//! connection. Its fields have the names of OpenTelemetry, so that
//! `tracing-opentelemetry` exports them as they are:
//!
//! | Field | Value |
//! |---|---|
//! | `db.system.name` | `postgresql` |
//! | `db.query.text` | The SQL, with `$1`, `$2` and so on for its parameters |
//! | `db.response.returned_rows` | The number of rows that the query returned |
//! | `rows_affected` | The number of rows that a write without `returning` affected (not an OpenTelemetry name) |
//! | `db.response.status_code` | Postgres's error code, such as `23505` |
//! | `error.type` | The same code, or `pool_timeout`, `pool`, `client` (the connection broke, or a parameter does not fit), `decode`, or `query` (too few columns, or an open stream) |
//! | `otel.kind`, `otel.status_code` | `client`, and `error` when the query failed |
//!
//! No field contains a parameter. The message of an error is not a field,
//! because Postgres can quote a parameter in it. The SQL does contain what you
//! write into its text, with `inline_params`, `comment` or `identifier`.
//!
//! A query whose future was dropped, for example on a timeout, has no row
//! count and no error. The rollback of a dropped transaction, or of a nested
//! one that failed, has no span, because nothing waits for its end. A query
//! that the query builder refuses has none either, because it is never sent.
//! When `one` or `optional` refuses the number of rows, the span shows that
//! number and no error.
//!
//! The span of a [stream](mizzle::RowStream) lasts until it returns `None`, so
//! it includes the time that the caller spends between two rows. A stream that is
//! dropped earlier has no row count, as a dropped query.
//!
//! To turn the spans off while the program runs, filter their target, as in
//! `RUST_LOG=info,mizzle_postgres=off`.
//!
//! [`tracing`]: https://docs.rs/tracing

mod connection;
mod database;
mod error;
mod long_statements;
mod migrate;
mod open_stream;
mod params;
#[cfg(feature = "tracing")]
mod query_span;
mod row;
mod transaction;
mod transaction_options;
mod transaction_retries;

pub use database::Database;
/// The deadpool-postgres version this crate runs on. Build the pool with it,
/// so its version always matches [`Database::new`].
pub use deadpool_postgres;
pub use error::{Error, PostgresError};
pub use migrate::{MigrateError, MigrateOptions, migrate, migrate_with};
/// The tokio-postgres version this crate runs on, for its connection settings,
/// TLS and error codes.
pub use tokio_postgres;
pub use transaction::Transaction;
pub use transaction_options::TransactionOptions;

/// Without the feature `tracing`, a query has no span.
#[cfg(not(feature = "tracing"))]
mod query_span {
    use crate::Error;

    pub(crate) struct QuerySpan;

    impl QuerySpan {
        pub(crate) fn new(_sql: &str) -> Self {
            Self
        }

        pub(crate) async fn run<T>(
            &self,
            query: impl Future<Output = Result<T, Error>>,
        ) -> Result<T, Error> {
            query.await
        }

        pub(crate) fn record_rows(&self, _returned: usize) {}

        pub(crate) fn record_error(&self, _error: &Error) {}
    }

    pub(crate) async fn in_query_span<T>(
        _sql: &str,
        query: impl Future<Output = Result<T, Error>>,
    ) -> Result<T, Error> {
        query.await
    }
}
