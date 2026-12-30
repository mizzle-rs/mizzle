//! [`Connection`]: runs SQL on one connection of the pool, for a
//! [`Database`](crate::Database) and a [`Transaction`](crate::Transaction)
//! alike.
//!
//! It keeps what the next query must know about the earlier ones: whether one did
//! not finish, whether a stream is open (see `open_stream.rs`), whether one met a
//! conflict (see `transaction_retries.rs`), and the prepared statements.
//!
//! Postgres does not notice that the future of a query was dropped, and runs
//! the statement to its end. A pool would hand out the busy connection, and the
//! next query would wait. So `Connection` closes it instead. Asking Postgres to
//! cancel the statement needs the pool's TLS settings, which deadpool-postgres
//! keeps private, and a request that arrives late could cancel the next query.

use core::borrow::Borrow;
use core::future::poll_fn;
use core::pin::pin;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use core::task::Poll;
use std::sync::Arc;

use deadpool_postgres::Client;
use futures_util::{FutureExt, StreamExt};
use mizzle::{FromRow, ParamRef, QueryError};
use tokio_postgres::error::SqlState;
use tokio_postgres::{Column, RowStream, Statement};

use crate::long_statements::LongStatements;
use crate::params::PgParam;
use crate::row::{PgRow, column_readers};
use crate::{Error, PostgresError};

/// The most prepared statements that a connection keeps. SQL text can hold a
/// string from run time (a comment, an identifier) or one parameter per value
/// (`in_array`), so the number of different texts has no limit of its own.
const MAX_CACHED_STATEMENTS: usize = 256;

/// A connection of the pool, held for one query or for a transaction. Dropping
/// it gives it back, or closes it when a query on it did not finish or after
/// [`close_on_drop`](Self::close_on_drop).
#[derive(Debug)]
pub(crate) struct Connection {
    /// `None` only inside `drop`.
    client: Option<Client>,
    /// Those of all connections of the pool.
    long_statements: Arc<LongStatements>,
    /// The queries that started and did not finish. A query whose future is
    /// dropped never leaves this count.
    unfinished_queries: AtomicUsize,
    /// Whether the rows of a query are read one by one at this moment. The answer
    /// to another query comes after the last of them.
    has_open_stream: AtomicBool,
    /// Whether a query failed because of a conflict with another transaction.
    met_conflict: AtomicBool,
    /// Whether the pool must not get the connection back.
    close_on_drop: bool,
}

impl Connection {
    pub(crate) fn new(client: Client, long_statements: Arc<LongStatements>) -> Self {
        Self {
            client: Some(client),
            long_statements,
            unfinished_queries: AtomicUsize::new(0),
            has_open_stream: AtomicBool::new(false),
            met_conflict: AtomicBool::new(false),
            close_on_drop: false,
        }
    }

    /// Keeps the settings that a migration changed out of the pool.
    pub(crate) fn close_on_drop(&mut self) {
        self.close_on_drop = true;
    }

    /// Prepares `sql` once per connection, binds `params` in binary format and
    /// decodes each row as it arrives.
    pub(crate) async fn query<R>(&self, sql: &str, params: &[ParamRef<'_>]) -> Result<Vec<R>, Error>
    where
        R: FromRow + Send,
    {
        self.count_until_finished(async {
            let (statement, positions) = self.prepare_rows::<R>(sql).await?;
            let failed = |error| self.run_error(sql, error);
            let mut rows = pin!(self.send(sql, &statement, params).await?);
            let readers = column_readers(statement.columns());
            let mut decoded = Ok(Vec::new());
            while let Some(row) = rows.next().await {
                let row = match row.map_err(failed) {
                    Ok(row) => row,
                    // It can come from the wait below, and the first error says more.
                    Err(_) if decoded.is_err() => break,
                    Err(error) => return Err(error.into()),
                };
                let row = PgRow {
                    row: &row,
                    readers: &readers,
                };
                // After a row that does not decode, the others are read and dropped.
                // Otherwise the next query on this connection would wait for them.
                if let Ok(values) = &mut decoded {
                    match R::from_row_at(&row, &positions) {
                        Ok(value) => values.push(value),
                        Err(error) => decoded = Err(error),
                    }
                }
            }
            Ok(decoded?)
        })
        .await
    }

    /// Prepares `sql` once per connection, binds `params` in binary format and
    /// returns the rows affected.
    pub(crate) async fn execute(&self, sql: &str, params: &[ParamRef<'_>]) -> Result<u64, Error> {
        self.count_until_finished(async {
            let statement = self.prepare(sql).await?;
            let params = params.iter().copied().map(PgParam);
            let affected = self.client().execute_raw(&statement, params).await;
            Ok(affected.map_err(|error| self.run_error(sql, error))?)
        })
        .await
    }

    /// The statement for `sql`, prepared when this connection does not have it, and
    /// where `R` finds its columns.
    pub(crate) async fn prepare_rows<R: FromRow>(
        &self,
        sql: &str,
    ) -> Result<(Statement, Vec<usize>), Error> {
        let statement = self.prepare(sql).await?;
        let positions = find_columns::<R>(statement.columns()).inspect_err(|_| {
            // The statement can be older than a migration that adds the column, and
            // Postgres reports that only for a statement that runs.
            self.client().statement_cache.remove(sql, &[]);
        })?;
        Ok((statement, positions))
    }

    /// The statement for `sql`, prepared when this connection does not have it.
    async fn prepare(&self, sql: &str) -> Result<Statement, Error> {
        self.refuse_beside_open_stream()?;
        let cache = &self.client().statement_cache;
        let old_size = cache.size();
        let mut preparing = pin!(self.client().prepare_cached(sql));
        // A stream can start meanwhile. For a type that is new to the connection,
        // tokio-postgres then sends more queries, which would wait for its rows too.
        let prepared = poll_fn(|cx| {
            let prepared = preparing.as_mut().poll(cx);
            match self.refuse_beside_open_stream() {
                Ok(()) => prepared.map(Ok),
                Err(refused) => Poll::Ready(Err(refused)),
            }
        });
        let statement = prepared
            .await?
            .map_err(|error| self.postgres_error(sql, error))?;
        if cache.size() > old_size {
            self.long_statements.add(cache, sql);
        }
        if cache.size() > MAX_CACHED_STATEMENTS {
            // Postgres frees each statement once no running query uses it.
            cache.clear();
        }
        Ok(statement)
    }

    /// Without it, the query would wait forever for rows that nobody reads.
    fn refuse_beside_open_stream(&self) -> Result<(), QueryError> {
        if self.has_open_stream.load(Ordering::Relaxed) {
            return Err(QueryError::OpenStream);
        }
        Ok(())
    }

    /// Sends a prepared query, and waits until Postgres starts to answer.
    pub(crate) async fn send(
        &self,
        sql: &str,
        statement: &Statement,
        params: &[ParamRef<'_>],
    ) -> Result<RowStream, Error> {
        let params = params.iter().copied().map(PgParam);
        let rows = self.client().query_raw(statement, params).await;
        Ok(rows.map_err(|error| self.run_error(sql, error))?)
    }

    /// The error of a prepared statement that ran for `sql`. When the statement may
    /// be older than a change of its table, all statements of the connection are
    /// forgotten. Otherwise each later run would fail too.
    pub(crate) fn run_error(&self, sql: &str, error: tokio_postgres::Error) -> PostgresError {
        if can_mean_old_statement(&error) {
            self.client().statement_cache.clear();
        }
        self.postgres_error(sql, error)
    }

    /// The error of anything that Postgres or tokio-postgres refused.
    fn postgres_error(&self, sql: &str, error: tokio_postgres::Error) -> PostgresError {
        let error = PostgresError::new(sql, error);
        if error.is_conflict() {
            self.met_conflict.store(true, Ordering::Relaxed);
        }
        error
    }

    /// Whether a query failed because of a conflict with another transaction.
    pub(crate) fn met_conflict(&self) -> bool {
        self.met_conflict.load(Ordering::Relaxed)
    }

    /// Runs one or more statements without parameters or rows, such as `begin`.
    ///
    /// Dropping its future does not close the connection, because that could
    /// lose a `commit` that is not sent yet.
    pub(crate) async fn batch_execute(&self, sql: &str) -> Result<(), Error> {
        let done = self.client().batch_execute(sql).await;
        Ok(done.map_err(|error| self.postgres_error(sql, error))?)
    }

    /// Queues `sql` and ignores the answer. The first poll of `batch_execute`
    /// queues it, and tokio-postgres's connection task sends it. If queueing
    /// fails, the connection is closed: Postgres then rolls back by itself, and
    /// the pool drops the connection.
    pub(crate) fn send_without_waiting(&self, sql: &str) {
        let _ = self.client().batch_execute(sql).now_or_never();
    }

    /// Awaits `query`. When this future is dropped before the end, the count
    /// stays up.
    pub(crate) async fn count_until_finished<T>(&self, query: impl Future<Output = T>) -> T {
        self.unfinished_queries.fetch_add(1, Ordering::Relaxed);
        let result = query.await;
        self.unfinished_queries.fetch_sub(1, Ordering::Relaxed);
        result
    }

    #[expect(clippy::expect_used, reason = "only `drop` takes the client")]
    fn client(&self) -> &Client {
        self.client
            .as_ref()
            .expect("the client is there until drop")
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        let has_unfinished_query = *self.unfinished_queries.get_mut() > 0;
        if !has_unfinished_query && !self.close_on_drop {
            return;
        }
        if let Some(client) = self.client.take() {
            // Out of the pool, which may open another connection in its place.
            // Dropping the client outside the pool closes the connection.
            drop(Client::take(client));
        }
    }
}

/// A connection with a query whose rows are read one by one. Dropping it before
/// [`finish`](Self::finish) leaves the query unfinished. In a transaction the next
/// query then waits until tokio-postgres has thrown the other rows away.
pub(crate) struct StreamingConnection<C: Borrow<Connection>>(C);

impl<C: Borrow<Connection>> StreamingConnection<C> {
    pub(crate) fn new(connection: C) -> Self {
        let state = connection.borrow();
        state.has_open_stream.store(true, Ordering::Relaxed);
        state.unfinished_queries.fetch_add(1, Ordering::Relaxed);
        Self(connection)
    }

    pub(crate) fn get(&self) -> &Connection {
        self.0.borrow()
    }

    /// Postgres has sent everything.
    pub(crate) fn finish(self) {
        self.get()
            .unfinished_queries
            .fetch_sub(1, Ordering::Relaxed);
    }
}

impl<C: Borrow<Connection>> Drop for StreamingConnection<C> {
    fn drop(&mut self) {
        self.get().has_open_stream.store(false, Ordering::Relaxed);
    }
}

/// Whether `error` is one that a statement gives after a migration changed the
/// type of a result column or of a parameter. Each of them can have another
/// reason, and then the queries are only prepared again.
fn can_mean_old_statement(error: &tokio_postgres::Error) -> bool {
    let Some(code) = error.code() else {
        // tokio-postgres did not send a value, because its type is not the one
        // that the parameter had when the statement was prepared.
        return true;
    };
    [
        // `cached plan must not change result type`
        SqlState::FEATURE_NOT_SUPPORTED,
        // `cache lookup failed for type 16423`: its enum was dropped.
        SqlState::INTERNAL_ERROR,
        // `operator does not exist: status = text`
        SqlState::UNDEFINED_FUNCTION,
        // `column "status" is of type status but expression is of type text`
        SqlState::DATATYPE_MISMATCH,
    ]
    .contains(code)
}

/// Where `R` finds its columns, or why it cannot be read from these `columns`.
fn find_columns<R: FromRow>(columns: &[Column]) -> Result<Vec<usize>, Error> {
    let positions = R::find_columns(columns.iter().map(Column::name))?;
    let (needed, returned) = (R::COLUMN_COUNT, columns.len());
    if returned < needed {
        return Err(QueryError::TooFewColumns { needed, returned }.into());
    }
    Ok(positions)
}
