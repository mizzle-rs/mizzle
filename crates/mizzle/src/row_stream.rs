//! [`RowStream`]: rows that are read one by one, for a result too large for a
//! `Vec`.
//!
//! The standard library has no stable trait for a stream, and the core takes no
//! crate for it. So `RowStream` is a type with one closure from the driver, as
//! [`core::future::poll_fn`] is for a future.

use core::fmt;
use core::future::poll_fn;
use core::task::{Context, Poll};

/// The rows of a running query, read one by one, from
/// [`Select::stream`](crate::Select::stream),
/// [`ExecuteRows::stream`](crate::ExecuteRows::stream) or
/// [`Prepared::stream`](crate::Prepared::stream).
///
/// ```no_run
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "orders")]
/// struct Order {
///     id: i64,
///     total_cents: i64,
/// }
///
/// async fn print_csv<D: Session>(db: &D) -> Result<(), D::Error> {
///     let mut rows = db.select(()).from(orders).order_by(orders.id).stream().await?;
///     while let Some(order) = rows.try_next().await? {
///         println!("{},{}", order.id, order.total_cents);
///     }
///     Ok(())
/// }
/// ```
///
/// # The connection
///
/// An open stream holds a connection, until `try_next` returns `None` or an error
/// of the database, or until its drop. The last row does not end it, because
/// nothing says that no other row follows.
///
/// - On a pool, a query inside the loop takes a second connection. When every
///   connection of the pool has a stream whose loop waits for a second one, none
///   of them goes on.
/// - In a transaction, a query inside the loop is refused with
///   [`QueryError::OpenStream`](crate::QueryError::OpenStream), because its
///   answer would come after all rows of the stream. A commit does not compile
///   before the stream is dropped.
/// - A stream that is dropped earlier closes its connection, and the pool opens
///   another one when it needs it. In a transaction the next query waits until
///   the database has sent the remaining rows. When you need only the first
///   rows, add a [`limit`](crate::Select::limit) and still read until `None`.
///
/// Postgres counts the time in which you read the rows as part of the statement,
/// so a slow loop can reach its `statement_timeout`. In a transaction,
/// `set local statement_timeout = 0` turns it off.
///
/// # A stream of the futures crates
///
/// `RowStream` does not implement their trait `Stream`, because the standard
/// library has no such trait yet. [`poll_next`](Self::poll_next) makes one:
/// `futures_util::stream::poll_fn(move |cx| rows.poll_next(cx))`.
///
/// It borrows the database `'a`. A response body has to own what it reads, so
/// move a clone of the database into a task that reads the rows and sends them
/// through a channel.
#[must_use = "a stream returns no row until `try_next` reads it"]
pub struct RowStream<'a, R, E> {
    poll_next: Box<PollNext<'a, R, E>>,
}

type PollNext<'a, R, E> = dyn FnMut(&mut Context<'_>) -> Poll<Option<Result<R, E>>> + Send + 'a;

impl<'a, R, E> RowStream<'a, R, E> {
    /// Makes a stream from a function that polls for the next row. Drivers call it
    /// in [`Session::stream_raw`](crate::Session::stream_raw). After the last row
    /// the function returns `Poll::Ready(None)`, also when it is called again.
    ///
    /// ```
    /// use std::task::Poll;
    ///
    /// use mizzle::{QueryError, RowStream};
    ///
    /// /// The stream of a database in memory.
    /// fn stream_of(rows: Vec<i32>) -> RowStream<'static, i32, QueryError> {
    ///     let mut rows = rows.into_iter();
    ///     RowStream::new(move |_| Poll::Ready(rows.next().map(Ok)))
    /// }
    /// ```
    pub fn new(
        poll_next: impl FnMut(&mut Context<'_>) -> Poll<Option<Result<R, E>>> + Send + 'a,
    ) -> Self {
        Self {
            poll_next: Box::new(poll_next),
        }
    }

    /// The stream of a query without rows.
    pub(crate) fn empty() -> Self {
        Self::new(|_| Poll::Ready(None))
    }

    /// Waits for the next row, and returns `None` after the last one.
    ///
    /// Dropping its future loses no row: the next call returns it. After a row
    /// that does not decode, the next call returns the row behind it. After an
    /// error of the database the stream has ended.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "orders")]
    /// struct Order {
    ///     total_cents: i64,
    /// }
    ///
    /// async fn largest<D: Session>(db: &D) -> Result<i64, D::Error> {
    ///     let mut totals = db.select((orders.total_cents,)).from(orders).stream().await?;
    ///     let mut largest = 0;
    ///     while let Some((total,)) = totals.try_next().await? {
    ///         largest = largest.max(total);
    ///     }
    ///     Ok(largest)
    /// }
    /// ```
    pub async fn try_next(&mut self) -> Result<Option<R>, E> {
        poll_fn(|cx| self.poll_next(cx)).await.transpose()
    }

    /// Polls for the next row, as the trait `Stream` of the futures crates does.
    /// [`try_next`](Self::try_next) is the method to await.
    ///
    /// ```
    /// use std::task::{Context, Poll};
    ///
    /// use mizzle::RowStream;
    ///
    /// /// A response body, for example. `poll_frame` stands for a method that a
    /// /// trait of another crate asks for.
    /// struct Body<'a, E>(RowStream<'a, (String,), E>);
    ///
    /// impl<E> Body<'_, E> {
    ///     fn poll_frame(&mut self, cx: &mut Context<'_>) -> Poll<Option<Result<String, E>>> {
    ///         self.0.poll_next(cx).map_ok(|(line,)| line + "\n")
    ///     }
    /// }
    /// ```
    pub fn poll_next(&mut self, cx: &mut Context<'_>) -> Poll<Option<Result<R, E>>> {
        (self.poll_next)(cx)
    }

    /// The same stream with `convert` applied to each row.
    pub(crate) fn map<T>(mut self, convert: fn(R) -> T) -> RowStream<'a, T, E>
    where
        R: 'a,
        T: 'a,
        E: 'a,
    {
        RowStream::new(move |cx| self.poll_next(cx).map_ok(convert))
    }
}

impl<R, E> fmt::Debug for RowStream<'_, R, E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RowStream").finish_non_exhaustive()
    }
}
