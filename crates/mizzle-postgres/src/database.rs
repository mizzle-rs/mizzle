//! [`Database`]: a pool of Postgres connections that mizzle queries run on.

use core::fmt;
use std::sync::Arc;

use deadpool_postgres::Pool;
use mizzle::{FromRow, ParamRef, RowStream, Session};

use crate::connection::Connection;
use crate::long_statements::LongStatements;
use crate::open_stream::stream;
use crate::query_span::in_query_span;
use crate::transaction_retries::FailedTransaction;
use crate::{Error, Transaction, TransactionOptions};

/// A database handle over a deadpool-postgres [`Pool`]. Queries started from
/// it with the [`Session`] methods (`select`, `insert`, `update`, `delete`)
/// run on its connections.
///
/// Each query takes a connection from the pool and gives it back when it is
/// done, so two queries may run on different connections. Queries that belong
/// together go in a transaction: [`transaction`](Self::transaction) or
/// [`begin`](Self::begin). Clones share the pool and are cheap: give each task
/// or component its own.
///
/// Do not send `begin` or `set` with [`execute`](Session::execute): they change
/// the connection, and the next query that gets it from the pool may belong to
/// someone else. After a `begin`, the writes of that query may never be saved.
/// In a transaction, `set local` changes a setting until the transaction ends.
/// In the same way, `pg_advisory_lock` would stay locked on its connection: use
/// `pg_advisory_xact_lock` in a transaction.
///
/// Each connection keeps its prepared statements. When a migration changes the
/// columns that a query returns, or the type of a column that it compares or
/// writes, the query can fail once on each open connection, for example with
/// `cached plan must not change result type` or
/// `operator does not exist: status = text`. Then it works again, if its Rust
/// types fit the changed table.
///
/// ```no_run
/// use mizzle::prelude::*;
/// use mizzle_postgres::Database;
/// use mizzle_postgres::deadpool_postgres::{Manager, Pool};
/// use mizzle_postgres::tokio_postgres::NoTls;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
/// }
///
/// # async fn run() -> Result<(), Box<dyn std::error::Error>> {
/// let manager = Manager::new("postgres://localhost/app".parse()?, NoTls);
/// let db = Database::new(Pool::builder(manager).max_size(16).build()?);
///
/// let task_db = db.clone();
/// tokio::spawn(async move { task_db.delete(users).where_(eq(users.id, 1)).await });
/// let rows: Vec<User> = db.select(()).from(users).all().await?;
/// # Ok(())
/// # }
/// ```
#[derive(Clone)]
pub struct Database {
    pool: Pool,
    long_statements: Arc<LongStatements>,
}

/// Without the pool, whose settings have the host and the user of the database. A query
/// prints its `Database` too.
impl fmt::Debug for Database {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Database").finish_non_exhaustive()
    }
}

impl Database {
    /// Wraps a pool. This opens no connection: the pool connects when a query
    /// needs it. Keep a clone of the pool to close it on shutdown.
    ///
    /// Set Postgres's `client_connection_check_interval` and
    /// `statement_timeout`, as below. Dropping a query that runs, for example
    /// when an HTTP request times out, closes its connection, and the pool opens
    /// another one when it needs it. Postgres notices that only when it checks
    /// the connection, and by default it does not check while a statement runs.
    /// The old statements then run on, beside those of the new connections, and
    /// can use more connections than the pool's `max_size`.
    ///
    /// A dropped write may be saved or not. For a dropped query in a
    /// transaction, see [`Transaction`].
    ///
    /// ```no_run
    /// use std::time::Duration;
    ///
    /// use mizzle_postgres::Database;
    /// use mizzle_postgres::deadpool_postgres::{Manager, Pool, Runtime};
    /// use mizzle_postgres::tokio_postgres::{Config, NoTls};
    ///
    /// # fn run() -> Result<(), Box<dyn std::error::Error>> {
    /// let mut config: Config = "postgres://localhost/app".parse()?;
    /// config.options(concat!(
    ///     // Postgres stops a dropped query within a second (Postgres 14 or later).
    ///     "-c client_connection_check_interval=1s ",
    ///     // Postgres stops a statement that runs longer than this.
    ///     "-c statement_timeout=30s",
    /// ));
    ///
    /// let pool = Pool::builder(Manager::new(config, NoTls))
    ///     .max_size(16)
    ///     // Without a timeout, a query waits for a free connection forever.
    ///     .wait_timeout(Some(Duration::from_secs(5)))
    ///     // Without one, a server that accepts the connection and then says nothing
    ///     // stops a query forever.
    ///     .create_timeout(Some(Duration::from_secs(5)))
    ///     .runtime(Runtime::Tokio1)
    ///     .build()?;
    /// let db = Database::new(pool.clone());
    ///
    /// // On shutdown:
    /// pool.close();
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn new(pool: Pool) -> Self {
        Self {
            pool,
            long_statements: Arc::default(),
        }
    }

    /// Begins a transaction on a connection of its own and returns it as a
    /// value. End it with [`Transaction::commit`]. Dropping it rolls it back.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    /// use mizzle_postgres::{Database, Error};
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     balance: i32,
    /// }
    ///
    /// async fn pay(db: &Database, from: i32, to: i32) -> Result<(), Error> {
    ///     let tx = db.begin().await?;
    ///     tx.update(users)
    ///         .set(users.balance, sql!("{} - 10", users.balance))
    ///         .where_(eq(users.id, from))
    ///         .await?;
    ///     tx.update(users)
    ///         .set(users.balance, sql!("{} + 10", users.balance))
    ///         .where_(eq(users.id, to))
    ///         .await?;
    ///     tx.commit().await
    /// }
    /// ```
    pub async fn begin(&self) -> Result<Transaction, Error> {
        self.begin_with(TransactionOptions::new()).await
    }

    /// [`begin`](Self::begin) with an isolation level or other
    /// [`TransactionOptions`].
    ///
    /// ```no_run
    /// use mizzle_postgres::{Database, Error, Transaction, TransactionOptions};
    ///
    /// async fn begin_report(db: &Database) -> Result<Transaction, Error> {
    ///     db.begin_with(TransactionOptions::repeatable_read().read_only()).await
    /// }
    /// ```
    pub async fn begin_with(&self, options: TransactionOptions) -> Result<Transaction, Error> {
        let sql = options.begin_sql();
        in_query_span(&sql, async {
            Transaction::begin(self.connection().await?, &sql).await
        })
        .await
    }

    /// Runs `work` in a transaction, Drizzle's `db.transaction(..)`: commits
    /// when it returns `Ok`, and rolls back when it returns `Err`.
    ///
    /// Inside `work`, use `tx` for every query. A query on the `Database` runs on
    /// another connection, outside the transaction: a rollback does not undo it.
    ///
    /// The error type is yours, so that `work` can refuse for its own
    /// reasons. It must convert from [`Error`]. When nothing else tells the
    /// compiler which type it is, name it: `Ok::<_, Error>(())`.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    /// use mizzle_postgres::{Database, Error};
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     balance: i32,
    /// }
    ///
    /// async fn add_two(db: &Database, first: &User, second: &User) -> Result<(), Error> {
    ///     db.transaction(async |tx| {
    ///         tx.insert(users).values(first).await?;
    ///         tx.insert(users).values(second).await?;
    ///         Ok(())
    ///     })
    ///     .await
    /// }
    /// ```
    pub async fn transaction<T, E>(
        &self,
        work: impl AsyncFnOnce(&mut Transaction) -> Result<T, E>,
    ) -> Result<T, E>
    where
        E: From<Error>,
    {
        self.transaction_with(TransactionOptions::new(), work).await
    }

    /// [`transaction`](Self::transaction) with an isolation level or other
    /// [`TransactionOptions`], Drizzle's second argument.
    ///
    /// `work` runs once. When Postgres aborts the transaction because of a
    /// conflict with another one, you get the error. To run it again, use
    /// [`transaction_with_retries`](Self::transaction_with_retries).
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    /// use mizzle_postgres::{Database, Error, TransactionOptions};
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     balance: i32,
    /// }
    ///
    /// /// The users and their number, which agree even when another
    /// /// transaction adds a user between the two queries.
    /// async fn page(db: &Database) -> Result<(Vec<User>, i64), Error> {
    ///     let options = TransactionOptions::repeatable_read().read_only();
    ///     db.transaction_with(options, async |tx| {
    ///         let rows = tx.select(()).from(users).limit(20).all().await?;
    ///         let total = tx.count(users).await?;
    ///         Ok((rows, total))
    ///     })
    ///     .await
    /// }
    /// ```
    pub async fn transaction_with<T, E>(
        &self,
        options: TransactionOptions,
        work: impl AsyncFnOnce(&mut Transaction) -> Result<T, E>,
    ) -> Result<T, E>
    where
        E: From<Error>,
    {
        let result = self.run_once(options, work).await;
        result.map_err(|failed| failed.error)
    }

    /// Runs `work` in one transaction, and commits or rolls back.
    pub(crate) async fn run_once<T, E>(
        &self,
        options: TransactionOptions,
        work: impl AsyncFnOnce(&mut Transaction) -> Result<T, E>,
    ) -> Result<T, FailedTransaction<E>>
    where
        E: From<Error>,
    {
        let mut tx = self.begin_with(options).await?;
        match work(&mut tx).await {
            Ok(value) => {
                tx.commit().await?;
                Ok(value)
            }
            Err(error) => {
                // The type of `error` is the caller's, and may not say what failed.
                let by_conflict = tx.met_conflict();
                // The caller needs the first error. If this rollback fails,
                // the connection is broken and Postgres rolls back itself.
                let _ = tx.rollback().await;
                Err(FailedTransaction { error, by_conflict })
            }
        }
    }

    /// Takes a connection from the pool, and waits for a free one.
    async fn connection(&self) -> Result<Connection, Error> {
        let client = self.pool.get().await?;
        Ok(Connection::new(client, Arc::clone(&self.long_statements)))
    }
}

impl Session for Database {
    type Error = Error;

    /// Runs `sql` on a connection from the pool.
    async fn query_raw<R>(&self, sql: &str, params: &[ParamRef<'_>]) -> Result<Vec<R>, Error>
    where
        R: FromRow + Send,
    {
        in_query_span(sql, async {
            self.connection().await?.query(sql, params).await
        })
        .await
    }

    /// Runs `sql` on a connection from the pool, which the stream holds.
    async fn stream_raw<R>(
        &self,
        sql: &str,
        params: &[ParamRef<'_>],
    ) -> Result<RowStream<'_, R, Error>, Error>
    where
        R: FromRow + Send + 'static,
    {
        stream(self.connection(), sql, params).await
    }

    /// Runs `sql` on a connection from the pool.
    async fn execute_raw(&self, sql: &str, params: &[ParamRef<'_>]) -> Result<u64, Error> {
        in_query_span(sql, async {
            self.connection().await?.execute(sql, params).await
        })
        .await
    }
}
