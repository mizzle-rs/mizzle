//! The update builder: [`update`], [`UpdateBuilder::set`] and the clauses of
//! [`Update`], rendered as Drizzle's `PgDialect.buildUpdateQuery` does, and
//! run when awaited if it was started from a [`Session`].
//!
//! Each `set` writes one column. An update that reads other tables gets them
//! before its first `set`, in `update_from.rs`.

use core::future::{Future, IntoFuture};
use core::marker::PhantomData;
use core::pin::Pin;

use crate::cell::RowCells;
use crate::comment::QueryComment;
use crate::cte::WithClause;
use crate::row_count::{at_most_one, exactly_one};
use crate::select_row::query_rows;
use crate::sql::SqlWriter;
use crate::type_rules::{ColumnValue, Settable};
use crate::write_clauses::{Returning, UpdateClauses};
use crate::write_condition::WriteCondition;
use crate::{
    Column, Condition, FromSet, SelectRow, Selection, Session, Sql, StoredTable, Table, TableInfo,
    Value, WholeRows,
};

/// Starts an update of `table` that is only rendered, never run.
///
/// As with [`select`](crate::select()), this builds SQL without a database,
/// for [`Update::to_sql`]. To run an update, start it from a database with
/// [`Session::update`].
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
/// }
///
/// let (sql, params) = update(users).set(users.name, "Jane").where_(eq(users.id, 1)).to_sql();
/// assert_eq!(sql, r#"update "users" set "name" = $1 where "users"."id" = $2"#);
/// assert_eq!(params, [Value::Text("Jane".to_owned()), Value::I32(1)]);
/// ```
pub fn update<T: StoredTable>(table: T) -> UpdateBuilder<T> {
    UpdateBuilder::new((), table)
}

/// An update of table `T` that still needs a column to set. Created by
/// [`update`], or by [`Session::update`] with the database `D` it will run
/// on.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
/// }
///
/// let builder: UpdateBuilder<UserTable> = update(users);
/// let query: Update<UserTable> = builder.set(users.id, 2);
/// ```
#[derive(Debug, Clone)]
#[must_use = "an update needs `.set(column, value)`"]
pub struct UpdateBuilder<T, D = ()> {
    pub(crate) database: D,
    pub(crate) with: WithClause,
    table: PhantomData<fn() -> T>,
}

impl<T: Table, D> UpdateBuilder<T, D> {
    pub(crate) fn new(database: D, _table: T) -> Self {
        Self {
            database,
            with: WithClause::default(),
            table: PhantomData,
        }
    }

    pub(crate) fn with_ctes(mut self, with: WithClause) -> Self {
        self.with = with;
        self
    }

    /// Sets `column` to `value`, a value of the column's type (or a `&str`
    /// for a `String` column), another column, or a [`sql!`](crate::sql!)
    /// expression. Columns read the row's current values. A column that
    /// Postgres generates cannot be set. Chain [`Update::set`] for more columns.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     visits: i32,
    ///     note: Option<String>,
    /// }
    ///
    /// let (sql, params) = update(users).set(users.note, None).to_sql();
    /// assert_eq!(sql, r#"update "users" set "note" = $1"#);
    /// assert_eq!(params, [Value::Null]);
    ///
    /// let (_, params) = update(users).set(users.note, Some("new".into())).to_sql();
    /// assert_eq!(params, [Value::Text("new".to_owned())]);
    ///
    /// let (sql, _) = update(users).set(users.visits, sql!("{} + 1", users.visits)).to_sql();
    /// assert_eq!(sql, r#"update "users" set "visits" = "users"."visits" + 1"#);
    /// ```
    pub fn set<V, K: Settable, I>(
        self,
        column: Column<T, V, K>,
        value: impl ColumnValue<V, T, I>,
    ) -> Update<T, D> {
        Update::new(self.database, self.with, Sql::default()).set(column, value)
    }
}

/// An update of table `T` with at least one column to set.
///
/// `D` is the database the update runs on, as for [`Select`](crate::Select).
/// `S` holds the tables that the update can read: `T` alone, or a tuple of `T`
/// and the tables after [`UpdateBuilder::from`]. Awaiting an update started
/// with [`Session::update`] runs it and returns the number of rows updated.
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
/// async fn rename<D: Session>(db: &D, id: i32, name: &str) -> Result<u64, D::Error> {
///     db.update(users).set(users.name, name).where_(eq(users.id, id)).await
/// }
/// ```
#[derive(Debug, Clone)]
#[must_use = "a query does nothing until it is awaited or rendered with `to_sql`"]
pub struct Update<T, D = (), S = T> {
    database: D,
    clauses: UpdateClauses,
    tables: PhantomData<fn() -> (T, S)>,
}

impl<T: Table, D, S: FromSet> Update<T, D, S> {
    /// An update that sets no column yet. The caller sets the first one.
    pub(crate) fn new(database: D, with: WithClause, from: Sql) -> Self {
        // Without its filter, a CTE or a subquery in `from` can match more rows
        // to update.
        let where_ = if with.has_empty_condition() || from.has_unfiltered_subquery() {
            WriteCondition::Empty
        } else {
            WriteCondition::EveryRow
        };
        Self {
            database,
            clauses: UpdateClauses {
                with,
                table: TableInfo::of::<T>(),
                set: RowCells::new(T::COLUMNS),
                from,
                where_,
                tables: S::TABLES,
                returning: Returning::Nothing,
                comment: QueryComment::default(),
            },
            tables: PhantomData,
        }
    }

    pub(crate) fn into_clauses(self) -> UpdateClauses {
        let mut clauses = self.clauses;
        clauses.fill_unset_columns();
        clauses
    }

    /// Sets one more column. The `set` list renders in the table's column
    /// order, whatever order the calls come in, and setting a column again
    /// replaces its value.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     name: String,
    ///     age: i32,
    /// }
    ///
    /// let (sql, _) = update(users).set(users.age, 30).set(users.name, "John").to_sql();
    /// assert_eq!(sql, r#"update "users" set "name" = $1, "age" = $2"#);
    /// ```
    pub fn set<V, K: Settable, I>(
        mut self,
        column: Column<T, V, K>,
        value: impl ColumnValue<V, S, I>,
    ) -> Self {
        let value = value.into_cell();
        if value.has_unfiltered_subquery() {
            // The right rows would get the wrong value.
            self.clauses.where_ = WriteCondition::Empty;
        }
        self.clauses.set.set(column.name(), value);
        self
    }

    /// Updates only the rows that match `condition`, over columns of the
    /// updated table and of the tables after `from`. Without one, every row is
    /// updated. A second call joins its condition to the first with
    /// [`and`](crate::and), as for [`Select::where_`](crate::Select::where_).
    ///
    /// An empty condition, such as `and` of no filters, is an error when the
    /// update is awaited
    /// ([`QueryError::EmptyCondition`](crate::QueryError::EmptyCondition)),
    /// also next to a call with a real one, so a missing filter never updates
    /// more rows than intended. An empty condition in a subquery of
    /// `condition`, of `from` or of a value to write, or in a CTE, counts too.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     age: i32,
    /// }
    ///
    /// let (sql, _) = update(users).set(users.age, 30).where_(gt(users.id, 10)).to_sql();
    /// assert_eq!(sql, r#"update "users" set "age" = $1 where "users"."id" > $2"#);
    /// ```
    pub fn where_(mut self, condition: Condition<S>) -> Self {
        self.clauses.where_ = self.clauses.where_.and(condition);
        self
    }

    /// Puts a comment at the end of the update, for Postgres's logs and
    /// monitoring: a text, or a list of keys and values (see
    /// [`QueryComment`]). A second call replaces the first. Call it before
    /// `returning`.
    ///
    /// A connection keeps a limited number of prepared statements, one per SQL
    /// text. With a value that is new for each query, such as a request id,
    /// Postgres prepares each query again.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    /// }
    ///
    /// let (sql, _) = update(users).set(users.id, 2).comment("import").to_sql();
    /// assert_eq!(sql, r#"update "users" set "id" = $1 /*import*/"#);
    /// ```
    pub fn comment(mut self, comment: impl Into<QueryComment>) -> Self {
        self.clauses.comment = comment.into();
        self
    }

    /// Returns the updated rows, every column decoded into the table's
    /// struct: `returning "id", "name"`. After a `from`, each row is a tuple
    /// of the updated row and the rows of the other tables.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     name: String,
    /// }
    ///
    /// let (sql, _) = update(users).set(users.name, "Jane").returning().to_sql();
    /// assert_eq!(sql, r#"update "users" set "name" = $1 returning "id", "name""#);
    /// ```
    pub fn returning(self) -> UpdateReturning<T, WholeRows, D, S> {
        UpdateReturning::new(self, Returning::EveryColumn)
    }

    /// Returns only the listed columns or [`sql!`](crate::sql!) expressions
    /// of the updated rows, each row decoded into a tuple of their values.
    /// The list takes what a [select](crate::ColumnList) takes, so also groups
    /// and whole tables, and it names the columns as a select does.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     name: String,
    /// }
    ///
    /// let query: UpdateReturning<UserTable, (i32,)> =
    ///     update(users).set(users.name, "Jane").returning_columns((users.id,));
    /// let (sql, _) = query.to_sql();
    /// assert_eq!(sql, r#"update "users" set "name" = $1 returning "id""#);
    /// ```
    pub fn returning_columns<C, I>(self, columns: C) -> UpdateReturning<T, C::Row, D, S>
    where
        C: Selection<S, I>,
    {
        UpdateReturning::new(self, Returning::Columns(columns.into_sql()))
    }

    /// Renders the update: the SQL text with `$1`, `$2` and so on for the
    /// parameters, and the parameters in that order. Touches no database. After
    /// an empty condition the text has nothing after `where`, which Postgres
    /// rejects.
    ///
    /// Each call also calls the
    /// [`on_update_fn`](derive@crate::Table#values-from-a-function) of the
    /// columns that are not set.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(schema = "shop", name = "orders")]
    /// struct Order {
    ///     id: i64,
    ///     total_cents: i64,
    /// }
    ///
    /// let (sql, params) = update(orders).set(orders.total_cents, 0).where_(eq(orders.id, 7)).to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"update "shop"."orders" set "total_cents" = $1 where "shop"."orders"."id" = $2"#
    /// );
    /// assert_eq!(params, [Value::I64(0), Value::I64(7)]);
    /// ```
    #[must_use]
    pub fn to_sql(&self) -> (String, Vec<Value>) {
        let mut clauses = self.clauses.clone();
        clauses.fill_unset_columns();
        let mut writer = SqlWriter::new();
        clauses.write_sql(&mut writer);
        writer.into_owned()
    }
}

/// An update of table `T` that returns the updated rows. `R` says how each
/// decodes: [`WholeRows`] from [`Update::returning`], or a tuple of values
/// from [`Update::returning_columns`]. `S` is as for [`Update`].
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
/// async fn rename<D: Session>(db: &D, id: i32, name: &str) -> Result<Vec<User>, D::Error> {
///     db.update(users).set(users.name, name).where_(eq(users.id, id)).returning().await
/// }
/// ```
#[derive(Debug, Clone)]
#[must_use = "a query does nothing until it is awaited or rendered with `to_sql`"]
pub struct UpdateReturning<T, R, D = (), S = T> {
    database: D,
    clauses: UpdateClauses,
    row: PhantomData<fn() -> R>,
    tables: PhantomData<fn() -> (T, S)>,
}

impl<T: Table, R, D, S: FromSet> UpdateReturning<T, R, D, S> {
    fn new(update: Update<T, D, S>, returning: Returning) -> Self {
        let mut clauses = update.clauses;
        // No `set` can follow `returning`.
        clauses.fill_unset_columns();
        clauses.returning = returning;
        Self {
            database: update.database,
            clauses,
            row: PhantomData,
            tables: PhantomData,
        }
    }

    pub(crate) fn into_clauses(self) -> UpdateClauses {
        self.clauses
    }

    /// Renders the update with its `returning` list. Touches no database.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    /// }
    ///
    /// let (sql, params) = update(users).set(users.id, 2).returning().to_sql();
    /// assert_eq!(sql, r#"update "users" set "id" = $1 returning "id""#);
    /// assert_eq!(params, [Value::I32(2)]);
    /// ```
    #[must_use]
    pub fn to_sql(&self) -> (String, Vec<Value>) {
        let mut writer = SqlWriter::new();
        self.clauses.write_sql(&mut writer);
        writer.into_owned()
    }
}

impl<T, R, D, S> UpdateReturning<T, R, &D, S>
where
    T: Table,
    S: FromSet,
    R: SelectRow<S>,
    R::Row: Send,
    D: Session,
{
    /// Runs the update and returns the only updated row. No row is
    /// [`QueryError::NoRow`](crate::QueryError::NoRow), and several are
    /// [`QueryError::TooManyRows`](crate::QueryError::TooManyRows).
    ///
    /// The rows are counted after the update ran, so an error does not undo
    /// it. Run it in a transaction to roll it back.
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
    /// async fn rename<D: Session>(db: &D, id: i32, name: &str) -> Result<User, D::Error> {
    ///     db.update(users).set(users.name, name).where_(eq(users.id, id)).returning().one().await
    /// }
    /// ```
    pub async fn one(self) -> Result<R::Row, D::Error> {
        Ok(exactly_one(self.await?)?)
    }

    /// Runs the update and returns the only updated row, or `None` without one.
    /// Several rows are
    /// [`QueryError::TooManyRows`](crate::QueryError::TooManyRows), which, as
    /// with [`one`](Self::one), does not undo the update.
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
    /// /// Returns `None` when there is no such user.
    /// async fn rename<D: Session>(db: &D, id: i32, name: &str) -> Result<Option<User>, D::Error> {
    ///     let rename = db.update(users).set(users.name, name).where_(eq(users.id, id));
    ///     rename.returning().optional().await
    /// }
    /// ```
    pub async fn optional(self) -> Result<Option<R::Row>, D::Error> {
        Ok(at_most_one(self.await?)?)
    }
}

/// Awaiting an update started from a database runs it and returns the
/// number of rows updated. The future is boxed and `Send`, as for
/// every builder of a [`Session`].
impl<'a, T, D, S> IntoFuture for Update<T, &'a D, S>
where
    T: Table + 'a,
    S: FromSet + 'a,
    D: Session,
{
    type Output = Result<u64, D::Error>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send + 'a>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let mut clauses = self.clauses;
            clauses.fill_unset_columns();
            let (sql, params) = clauses.to_query()?.ready_to_send()?;
            self.database.execute_raw(&sql, &params).await
        })
    }
}

/// Awaiting an update with `returning` runs it and returns the updated rows.
impl<'a, T, R, D, S> IntoFuture for UpdateReturning<T, R, &'a D, S>
where
    T: Table + 'a,
    S: FromSet + 'a,
    R: SelectRow<S> + 'a,
    R::Row: Send,
    D: Session,
{
    type Output = Result<Vec<R::Row>, D::Error>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send + 'a>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let (sql, params) = self.clauses.to_query()?.ready_to_send()?;
            query_rows::<S, R, D>(self.database, &sql, &params).await
        })
    }
}
