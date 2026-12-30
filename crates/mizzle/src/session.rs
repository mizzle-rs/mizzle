//! [`Session`]: the database a query runs on, implemented by driver crates.
//!
//! Ported from Drizzle's `PgSession` and `PgDatabase`: the driver runs SQL
//! and decodes rows, the query builders render the SQL. A builder started
//! from a session runs on it: a select with `all`, `one`, `optional` or `stream`, and
//! `db.insert(table)`, `db.update(table)` or `db.delete(table)` when awaited.

use core::future::Future;

use crate::type_rules::SqlQuery;
use crate::{
    ColumnList, Cte, Delete, Execute, Expr, FromRow, InsertBuilder, ParamRef, QueryError,
    ReadableTable, RowStream, SelectBuilder, StoredTable, TableCount, UpdateBuilder, With,
};

/// A database that runs queries: a connection, a pool or a transaction.
///
/// A driver crate implements it: `mizzle-postgres` does for tokio-postgres.
/// Queries start from its methods. A select runs with
/// [`all`](crate::Select::all), [`one`](crate::Select::one),
/// [`optional`](crate::Select::optional) or [`stream`](crate::Select::stream):
///
/// ```no_run
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
/// }
///
/// async fn johns<D: Session>(db: &D) -> Result<Vec<User>, D::Error> {
///     db.select(()).from(users).where_(eq(users.name, "John")).all().await
/// }
/// ```
///
/// Every other query, such as an insert, runs when awaited. Its future is boxed,
/// because the driver's query future is an `impl Future`, which the associated
/// type of `IntoFuture` cannot name on stable Rust. All futures are `Send`, so a
/// query can run inside `tokio::spawn`.
pub trait Session: Sync {
    /// The driver's error, for a failed query or a row that did not decode.
    /// It converts from [`QueryError`], for a query that a builder refuses to
    /// send, or that returns too few columns, or too few or too many rows.
    type Error: core::error::Error + From<QueryError> + Send + Sync + 'static;

    /// Runs `sql` with `params` as its `$1`, `$2` and so on, and decodes every
    /// result row into `R`. Drivers implement it, and query builders call it when
    /// they run. A driver that knows the columns before the query runs calls
    /// [`FromRow::find_columns`] then, and refuses a query with fewer columns than
    /// [`FromRow::COLUMN_COUNT`], with [`QueryError::TooFewColumns`].
    ///
    /// Write a query of your own with [`execute`](Self::execute) instead.
    /// `query_raw` takes any string, so text from a user in it is an SQL
    /// injection.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// async fn version<D: Session>(db: &D) -> Result<Vec<(String,)>, D::Error> {
    ///     db.query_raw("select version()", &[]).await
    /// }
    /// ```
    fn query_raw<R>(
        &self,
        sql: &str,
        params: &[ParamRef<'_>],
    ) -> impl Future<Output = Result<Vec<R>, Self::Error>> + Send
    where
        R: FromRow + Send;

    /// Runs `sql` with `params` as its `$1`, `$2` and so on, and returns the
    /// number of rows it affected. As [`query_raw`](Self::query_raw), it is for
    /// drivers and query builders: use [`execute`](Self::execute) instead.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// async fn rename<D: Session>(db: &D) -> Result<u64, D::Error> {
    ///     db.execute_raw(r#"update "users" set "name" = $1"#, &["Jane".into()]).await
    /// }
    /// ```
    fn execute_raw(
        &self,
        sql: &str,
        params: &[ParamRef<'_>],
    ) -> impl Future<Output = Result<u64, Self::Error>> + Send;

    /// Runs `sql` as [`query_raw`](Self::query_raw) does, and returns its rows one
    /// by one. As that method, it is for drivers and query builders: use
    /// [`Select::stream`](crate::Select::stream) or
    /// [`ExecuteRows::stream`](crate::ExecuteRows::stream) instead.
    ///
    /// A driver must not collect the rows first. When its connection cannot run
    /// another query before the stream returns `None`, it refuses one with
    /// [`QueryError::OpenStream`].
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// async fn sum<D: Session>(db: &D) -> Result<i64, D::Error> {
    ///     let query = "select n from generate_series(1::bigint, 1000000) as n";
    ///     let mut rows = db.stream_raw::<(i64,)>(query, &[]).await?;
    ///     let mut sum = 0;
    ///     while let Some((n,)) = rows.try_next().await? {
    ///         sum += n;
    ///     }
    ///     Ok(sum)
    /// }
    /// ```
    fn stream_raw<R>(
        &self,
        sql: &str,
        params: &[ParamRef<'_>],
    ) -> impl Future<Output = Result<RowStream<'_, R, Self::Error>, Self::Error>> + Send
    where
        R: FromRow + Send + 'static;

    /// Runs a whole query written in [`sql!`](crate::sql!), Drizzle's
    /// ``db.execute(sql`..`)``, for SQL that the builders do not have. Awaited,
    /// it returns the number of rows. [`rows`](Execute::rows) returns the rows
    /// themselves.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     name: String,
    /// }
    ///
    /// async fn sample<D: Session>(db: &D, percent: f32) -> Result<Vec<User>, D::Error> {
    ///     let query = sql!("select * from {} tablesample system ({})", users, percent);
    ///     db.execute(query).rows().await
    /// }
    /// ```
    ///
    /// The compiler does not read the text: columns of any table compile in it.
    /// For [`rows`](Execute::rows), the driver checks before the query runs that
    /// it returns the columns that are read: their names for a struct, their
    /// number for a tuple. Whether a value fits its Rust type shows only when its
    /// row is decoded, after a write ran. The text is one statement, because
    /// Postgres does not take several with parameters.
    ///
    /// When the text contains the word `insert`, `update`, `delete` or `merge`,
    /// and a subquery in it got an empty condition, such as
    /// [`and`](crate::and) of no filters, the query is not sent. The error is
    /// [`QueryError::EmptyCondition`].
    fn execute(&self, query: Expr<(), SqlQuery>) -> Execute<&Self> {
        Execute::new(self, query)
    }

    /// Starts a select query on this database, Drizzle's `db.select()`.
    ///
    /// `select(())` returns whole rows, decoded into the table's struct.
    /// `select((users.id, users.name))` returns only these columns, decoded into
    /// a tuple: see [`ColumnList`] for everything a list can hold.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     name: String,
    /// }
    ///
    /// async fn all_users<D: Session>(db: &D) -> Result<Vec<User>, D::Error> {
    ///     db.select(()).from(users).all().await
    /// }
    ///
    /// async fn all_names<D: Session>(db: &D) -> Result<Vec<(String,)>, D::Error> {
    ///     db.select((users.name,)).from(users).all().await
    /// }
    /// ```
    fn select<C: ColumnList>(&self, columns: C) -> SelectBuilder<&Self, C> {
        SelectBuilder::new(self, columns)
    }

    /// Starts a `select distinct` on this database, Drizzle's
    /// `db.selectDistinct()`: of the rows that are equal in every selected
    /// value, it returns one. To compare only some values, use
    /// [`distinct_on`](crate::Select::distinct_on).
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     name: String,
    /// }
    ///
    /// async fn names<D: Session>(db: &D) -> Result<Vec<(String,)>, D::Error> {
    ///     db.select_distinct((users.name,)).from(users).all().await
    /// }
    /// ```
    fn select_distinct<C: ColumnList>(&self, columns: C) -> SelectBuilder<&Self, C> {
        SelectBuilder::new(self, columns).distinct()
    }

    /// Starts a query with CTEs on this database, Drizzle's `db.with(a, b)`.
    /// The query after them, and each CTE after another, can read them by name,
    /// with [`cte`](crate::cte()). [`Select::as_cte`](crate::Select::as_cte)
    /// makes one, and so does `as_cte` of an insert, an update or a delete (see
    /// [`DeleteReturning::as_cte`](crate::DeleteReturning::as_cte)). [`With`]
    /// says when an empty condition in a CTE is an error.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "orders")]
    /// struct Order {
    ///     customer_id: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(subquery, name = "order_counts")]
    /// struct OrderCount {
    ///     customer_id: i32,
    ///     orders: i64,
    /// }
    ///
    /// async fn most_orders<D: Session>(db: &D) -> Result<Vec<OrderCount>, D::Error> {
    ///     let counts = db
    ///         .select((orders.customer_id, count()))
    ///         .from(orders)
    ///         .group_by(orders.customer_id)
    ///         .as_cte(order_counts);
    ///     let most = sql!("(select max({}) from {})", order_counts.orders, cte(order_counts));
    ///     db.with([counts])
    ///         .select(())
    ///         .from(cte(order_counts))
    ///         .where_(eq(order_counts.orders, most))
    ///         .all()
    ///         .await
    /// }
    /// ```
    fn with(&self, ctes: impl IntoIterator<Item = Cte>) -> With<&Self> {
        With::new(self, ctes)
    }

    /// Counts the rows of `table`, a table or a view, on this database, Drizzle's
    /// `db.$count(table)`. Add [`where_`](TableCount::where_) to count some
    /// of them. To count per group, select the function
    /// [`count()`](crate::count) with a [`group_by`](crate::Select::group_by).
    /// To list the count in another query, call
    /// [`as_value`](TableCount::as_value).
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    /// }
    ///
    /// async fn user_count<D: Session>(db: &D) -> Result<i64, D::Error> {
    ///     db.count(users).await
    /// }
    /// ```
    fn count<T: ReadableTable>(&self, table: T) -> TableCount<T, &Self> {
        TableCount::new(self, table)
    }

    /// Starts an insert into `table` on this database, Drizzle's
    /// `db.insert(table)`.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    /// }
    ///
    /// async fn add<D: Session>(db: &D, user: &User) -> Result<u64, D::Error> {
    ///     db.insert(users).values(user).await
    /// }
    /// ```
    fn insert<T: StoredTable>(&self, table: T) -> InsertBuilder<T, &Self> {
        InsertBuilder::new(self, table)
    }

    /// Starts an update of `table` on this database, Drizzle's
    /// `db.update(table)`.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     name: String,
    /// }
    ///
    /// async fn rename<D: Session>(db: &D, id: i32) -> Result<u64, D::Error> {
    ///     db.update(users).set(users.name, "Jane").where_(eq(users.id, id)).await
    /// }
    /// ```
    fn update<T: StoredTable>(&self, table: T) -> UpdateBuilder<T, &Self> {
        UpdateBuilder::new(self, table)
    }

    /// Starts a delete from `table` on this database, Drizzle's
    /// `db.delete(table)`.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    /// }
    ///
    /// async fn remove<D: Session>(db: &D, id: i32) -> Result<u64, D::Error> {
    ///     db.delete(users).where_(eq(users.id, id)).await
    /// }
    /// ```
    fn delete<T: StoredTable>(&self, table: T) -> Delete<T, &Self> {
        Delete::new(self, table)
    }
}
