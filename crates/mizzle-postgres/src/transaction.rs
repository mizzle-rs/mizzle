//! [`Transaction`]: queries that are saved together or not at all.
//!
//! Every way to end without a commit goes through `Drop`: an early return, a
//! panic, a cancelled future. `Drop` cannot wait for Postgres, so it puts the
//! rollback in the connection's queue ([`Connection::send_without_waiting`]). A
//! connection runs its queue in order, so whoever uses it next, from the pool
//! or in the outer transaction, comes after the rollback. When the future of a
//! query was dropped too, [`Connection`] closes the connection, and Postgres
//! rolls back by itself.

use mizzle::{FromRow, ParamRef, RowStream, Session};

use crate::Error;
use crate::connection::Connection;
use crate::open_stream::stream;
use crate::query_span::in_query_span;

/// An open transaction, from [`Database::begin`](crate::Database::begin) or
/// [`Database::transaction`](crate::Database::transaction).
///
/// It runs queries like a [`Database`](crate::Database), through the
/// [`Session`] methods, and holds one connection of the pool until it ends.
/// Dropping it without [`commit`](Self::commit) rolls it back. It borrows
/// nothing, so it can be boxed, stored and moved to another task.
///
/// When you drop the future of a query and keep the transaction, the query runs
/// to its end, and the next one waits for it. When you drop both, as an HTTP
/// timeout does, the connection is closed, see
/// [`Database::new`](crate::Database::new).
///
/// Until a [`RowStream`] of the transaction returns `None` or is dropped, another
/// query is refused with [`QueryError::OpenStream`](mizzle::QueryError::OpenStream).
///
/// ```no_run
/// use mizzle::prelude::*;
/// use mizzle_postgres::{Database, Error};
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
/// }
///
/// // Takes a `Database` or a `Transaction`.
/// async fn add<D: Session>(db: &D, user: &User) -> Result<u64, D::Error> {
///     db.insert(users).values(user).await
/// }
///
/// async fn add_both(db: &Database, first: &User, second: &User) -> Result<(), Error> {
///     let tx = db.begin().await?;
///     add(&tx, first).await?;
///     add(&tx, second).await?; // an error here drops `tx`, which undoes the first insert
///     tx.commit().await
/// }
/// ```
#[derive(Debug)]
#[must_use = "dropping a transaction rolls it back"]
pub struct Transaction {
    connection: Connection,
    /// Whether dropping the value must roll back.
    open: bool,
    /// How many nested transactions are open.
    depth: usize,
}

impl Transaction {
    /// Runs `begin_sql`, which begins the transaction, on `connection`.
    pub(crate) async fn begin(connection: Connection, begin_sql: &str) -> Result<Self, Error> {
        // Built before `begin` is sent, so that a caller who stops waiting
        // for the answer drops it, and that rolls back.
        let transaction = Self {
            connection,
            open: true,
            depth: 0,
        };
        transaction.connection.batch_execute(begin_sql).await?;
        Ok(transaction)
    }

    /// Saves every write of the transaction.
    ///
    /// Fails when an earlier statement failed, even if its error was ignored:
    /// Postgres has then given up the transaction, and nothing is saved.
    ///
    /// When the connection breaks during the commit, or a timeout drops this
    /// future, the writes may be saved all the same. Before you run the
    /// transaction again, check whether they are, or make a second run
    /// harmless, for example with a unique key.
    pub async fn commit(mut self) -> Result<(), Error> {
        self.commit_and_keep_connection().await
    }

    /// [`commit`](Self::commit) for a migration that goes on without a
    /// transaction: each later query on `self` is saved by itself.
    pub(crate) async fn commit_and_keep_connection(&mut self) -> Result<(), Error> {
        // Postgres answers a lone `commit` in a failed transaction with a
        // rollback and no error. `select 1` turns that into an error.
        self.run("select 1; commit").await?;
        self.open = false;
        Ok(())
    }

    /// Undoes every write of the transaction, and waits until Postgres has
    /// done so. Dropping the transaction does the same without waiting.
    pub async fn rollback(mut self) -> Result<(), Error> {
        self.run("rollback").await?;
        self.open = false;
        Ok(())
    }

    /// Runs `work` in a nested transaction, Drizzle's `tx.transaction(..)`: a
    /// savepoint. When `work` returns `Err`, only its own writes are undone,
    /// and this transaction can go on. When it returns `Ok`, its writes are
    /// saved once this transaction commits.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    /// use mizzle_postgres::{Database, Error};
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    /// }
    ///
    /// /// Adds the users whose id is still free.
    /// async fn add_missing(db: &Database, new_users: &[User]) -> Result<(), Error> {
    ///     let mut tx = db.begin().await?;
    ///     for user in new_users {
    ///         let added = tx
    ///             .transaction(async |nested| nested.insert(users).values(user).await)
    ///             .await;
    ///         if let Err(error) = added
    ///             && !error.is_unique_violation("users_pkey")
    ///         {
    ///             return Err(error);
    ///         }
    ///     }
    ///     tx.commit().await
    /// }
    /// ```
    pub async fn transaction<T, E>(
        &mut self,
        work: impl AsyncFnOnce(&mut Transaction) -> Result<T, E>,
    ) -> Result<T, E>
    where
        E: From<Error>,
    {
        let savepoint = Savepoint::begin(self).await?;
        let value = work(savepoint.transaction).await?;
        savepoint.release().await?;
        Ok(value)
    }

    /// Whether a query failed because of a conflict with another transaction,
    /// also in a nested transaction.
    pub(crate) fn met_conflict(&self) -> bool {
        self.connection.met_conflict()
    }

    /// Closes the connection when the transaction ends, instead of giving it back
    /// to the pool.
    pub(crate) fn close_connection_at_the_end(&mut self) {
        self.connection.close_on_drop();
    }

    /// Runs one or more statements without parameters or rows, such as `rollback`
    /// or a part of a migration.
    pub(crate) async fn run(&self, sql: &str) -> Result<(), Error> {
        in_query_span(sql, self.connection.batch_execute(sql)).await
    }
}

impl Drop for Transaction {
    fn drop(&mut self) {
        if self.open {
            self.connection.send_without_waiting("rollback");
        }
    }
}

impl Session for Transaction {
    type Error = Error;

    /// Runs `sql` in the transaction, on its connection.
    async fn query_raw<R>(&self, sql: &str, params: &[ParamRef<'_>]) -> Result<Vec<R>, Error>
    where
        R: FromRow + Send,
    {
        in_query_span(sql, self.connection.query(sql, params)).await
    }

    /// Runs `sql` in the transaction, on its connection. Until the stream returns
    /// `None` or is dropped, the transaction refuses other queries.
    async fn stream_raw<R>(
        &self,
        sql: &str,
        params: &[ParamRef<'_>],
    ) -> Result<RowStream<'_, R, Error>, Error>
    where
        R: FromRow + Send + 'static,
    {
        stream(async { Ok(&self.connection) }, sql, params).await
    }

    /// Runs `sql` in the transaction, on its connection.
    async fn execute_raw(&self, sql: &str, params: &[ParamRef<'_>]) -> Result<u64, Error> {
        in_query_span(sql, self.connection.execute(sql, params)).await
    }
}

/// A nested transaction in progress. Dropping it before
/// [`release`](Self::release) undoes the writes made since it began.
struct Savepoint<'a> {
    transaction: &'a mut Transaction,
    released: bool,
}

impl<'a> Savepoint<'a> {
    async fn begin(transaction: &'a mut Transaction) -> Result<Self, Error> {
        transaction.depth += 1;
        let savepoint = Self {
            transaction,
            released: false,
        };
        savepoint.run("savepoint").await?;
        Ok(savepoint)
    }

    async fn release(mut self) -> Result<(), Error> {
        self.run("release savepoint").await?;
        self.released = true;
        Ok(())
    }

    async fn run(&self, command: &str) -> Result<(), Error> {
        let sql = format!("{command} {}", self.name());
        self.transaction.run(&sql).await
    }

    /// `sp1`, `sp2` and so on by nesting depth, as in Drizzle.
    fn name(&self) -> String {
        format!("sp{}", self.transaction.depth)
    }
}

impl Drop for Savepoint<'_> {
    fn drop(&mut self) {
        if !self.released {
            // `rollback to` keeps the savepoint. Left there, the cleanup of a
            // later nested transaction that failed to start would find it and
            // revive a failed outer transaction.
            //
            // After a cancelled `release` the savepoint may be gone, and its
            // writes belong to the outer transaction. `rollback to` then fails,
            // and the outer transaction with it, so they are not saved.
            let name = self.name();
            let sql = format!("rollback to savepoint {name}; release savepoint {name}");
            self.transaction.connection.send_without_waiting(&sql);
        }
        self.transaction.depth -= 1;
    }
}
