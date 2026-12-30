//! [`stream`]: runs a query whose rows the caller reads one by one, for a
//! [`Database`](crate::Database) and a [`Transaction`](crate::Transaction) alike.
//!
//! While rows are unread, tokio-postgres stops reading from the connection, so
//! the answer to another query on it would never come. [`StreamingConnection`]
//! makes [`Connection`] refuse such a query. It also counts the query as
//! unfinished until the stream returns `None`, so a stream that is dropped earlier
//! closes its connection, as a dropped query does.

use std::borrow::Borrow;
use std::pin::Pin;
use std::task::{Context, Poll, ready};

use futures_util::Stream;
use mizzle::{FromRow, FromValueError, ParamRef, RowStream};
use tokio_postgres::Row;

use crate::Error;
use crate::connection::{Connection, StreamingConnection};
use crate::query_span::QuerySpan;
use crate::row::{ColumnReader, PgRow, column_readers};

/// Runs `sql` on the connection that `connect` gives, and returns its rows as they
/// arrive. A stream from the pool owns its connection, and one in a transaction
/// borrows it.
pub(crate) async fn stream<'a, R, C>(
    connect: impl Future<Output = Result<C, Error>>,
    sql: &str,
    params: &[ParamRef<'_>],
) -> Result<RowStream<'a, R, Error>, Error>
where
    R: FromRow + Send + 'static,
    C: Borrow<Connection> + Send + 'a,
{
    let span = QuerySpan::new(sql);
    let query = span
        .run(async { StreamedQuery::start::<R>(connect.await?, sql, params).await })
        .await?;
    let mut open = Some(OpenStream {
        query,
        returned_rows: 0,
        span,
    });
    Ok(RowStream::new(move |cx| poll_next(&mut open, cx)))
}

/// A stream that did not return `None` or an error of the database yet.
struct OpenStream<C: Borrow<Connection>> {
    query: StreamedQuery<C>,
    returned_rows: usize,
    span: QuerySpan,
}

/// The next row of `open`, which is `None` after the end of the query. The
/// connection is then free, also while the caller still has the stream.
fn poll_next<R, C>(
    open: &mut Option<OpenStream<C>>,
    cx: &mut Context<'_>,
) -> Poll<Option<Result<R, Error>>>
where
    R: FromRow,
    C: Borrow<Connection>,
{
    let Some(stream) = open else {
        return Poll::Ready(None);
    };
    match ready!(stream.query.rows.as_mut().poll_next(cx)) {
        Some(Ok(row)) => {
            stream.returned_rows += 1;
            let decoded = stream.query.decode(&row);
            if let Err(error) = &decoded {
                stream.span.record_error(error);
            }
            Poll::Ready(Some(decoded))
        }
        Some(Err(error)) => {
            let error = stream.query.run_error(error);
            stream.span.record_error(&error);
            end(open);
            Poll::Ready(Some(Err(error)))
        }
        None => {
            stream.span.record_rows(stream.returned_rows);
            end(open);
            Poll::Ready(None)
        }
    }
}

/// Postgres has finished the query.
fn end<C: Borrow<Connection>>(open: &mut Option<OpenStream<C>>) {
    if let Some(stream) = open.take() {
        stream.query.connection.finish();
    }
}

/// A query that Postgres runs, and how to read its rows.
struct StreamedQuery<C: Borrow<Connection>> {
    rows: Pin<Box<tokio_postgres::RowStream>>,
    readers: Vec<Result<ColumnReader, FromValueError>>,
    /// Where the row type finds its columns, see [`FromRow::find_columns`].
    positions: Vec<usize>,
    sql: String,
    connection: StreamingConnection<C>,
}

impl<C: Borrow<Connection>> StreamedQuery<C> {
    async fn start<R: FromRow>(
        connection: C,
        sql: &str,
        params: &[ParamRef<'_>],
    ) -> Result<Self, Error> {
        let idle: &Connection = connection.borrow();
        let prepared = idle.count_until_finished(idle.prepare_rows::<R>(sql)).await;
        let (statement, positions) = prepared?;
        let connection = StreamingConnection::new(connection);
        match connection.get().send(sql, &statement, params).await {
            Ok(rows) => Ok(Self {
                rows: Box::pin(rows),
                readers: column_readers(statement.columns()),
                positions,
                sql: sql.to_owned(),
                connection,
            }),
            Err(error) => {
                connection.finish();
                Err(error)
            }
        }
    }

    fn decode<R: FromRow>(&self, row: &Row) -> Result<R, Error> {
        let row = PgRow {
            row,
            readers: &self.readers,
        };
        Ok(R::from_row_at(&row, &self.positions)?)
    }

    fn run_error(&self, error: tokio_postgres::Error) -> Error {
        self.connection.get().run_error(&self.sql, error).into()
    }
}
