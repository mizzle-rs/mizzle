//! The `tracing` span of each query, for the feature `tracing`. `lib.rs` has
//! the version without the feature, and the table of the fields for users.

use deadpool_postgres::PoolError;
use tokio_postgres::error::SqlState;
use tracing::field::Empty;
use tracing::{Instrument, Span};

use crate::{Error, Transaction};

/// Runs `query`, which sends `sql`, in a span of its own.
pub(crate) async fn in_query_span<T: RowCount>(
    sql: &str,
    query: impl Future<Output = Result<T, Error>>,
) -> Result<T, Error> {
    let span = QuerySpan::new(sql);
    let result = span.run(query).await;
    if let Ok(value) = &result {
        value.record_rows(&span);
    }
    result
}

/// The span of one query. A [stream](mizzle::RowStream) keeps it until its last
/// row.
pub(crate) struct QuerySpan(Span);

impl QuerySpan {
    pub(crate) fn new(sql: &str) -> Self {
        // OpenTelemetry's names. A name for the kind of query, such as `select`,
        // must not come from the SQL text, so the span is named after the database.
        Self(tracing::info_span!(
            target: "mizzle_postgres",
            "postgresql",
            otel.kind = "client",
            db.system.name = "postgresql",
            db.query.text = sql,
            db.response.returned_rows = Empty,
            // Not from OpenTelemetry, which has no name for it.
            rows_affected = Empty,
            db.response.status_code = Empty,
            error.type = Empty,
            otel.status_code = Empty,
        ))
    }

    /// Awaits `query` in the span, and records its error.
    pub(crate) async fn run<T>(
        &self,
        query: impl Future<Output = Result<T, Error>>,
    ) -> Result<T, Error> {
        let result = query.instrument(self.0.clone()).await;
        if let Err(error) = &result {
            self.record_error(error);
        }
        result
    }

    pub(crate) fn record_rows(&self, returned: usize) {
        self.0.record("db.response.returned_rows", returned);
    }

    /// Records what kind of error it is. The message stays out, because Postgres
    /// can quote a parameter in it.
    pub(crate) fn record_error(&self, error: &Error) {
        self.0.record("otel.status_code", "error");
        if let Some(code) = postgres_code(error) {
            self.0.record("db.response.status_code", code.code());
            self.0.record("error.type", code.code());
            return;
        }
        let error_type = match error {
            Error::Pool(PoolError::Timeout(_)) => "pool_timeout",
            Error::Pool(_) => "pool",
            Error::Postgres(_) => "client",
            Error::Decode(_) => "decode",
            // The driver refused it. What the query builder refuses has no span.
            Error::Query(_) => "query",
        };
        self.0.record("error.type", error_type);
    }
}

/// What a query returns, and the number of rows in it.
pub(crate) trait RowCount {
    fn record_rows(&self, span: &QuerySpan);
}

impl<R> RowCount for Vec<R> {
    fn record_rows(&self, span: &QuerySpan) {
        span.record_rows(self.len());
    }
}

/// The rows that a write affected.
impl RowCount for u64 {
    fn record_rows(&self, span: &QuerySpan) {
        span.0.record("rows_affected", *self);
    }
}

/// A command without rows, such as `commit`.
impl RowCount for () {
    fn record_rows(&self, _span: &QuerySpan) {}
}

/// What `begin` returns.
impl RowCount for Transaction {
    fn record_rows(&self, _span: &QuerySpan) {}
}

/// Postgres's code, when the error came from Postgres.
fn postgres_code(error: &Error) -> Option<&SqlState> {
    match error {
        Error::Postgres(error) => error.code(),
        // Postgres refused the connection.
        Error::Pool(PoolError::Backend(error)) => error.code(),
        _ => None,
    }
}
