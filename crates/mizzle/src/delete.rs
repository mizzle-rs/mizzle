//! The delete builder: [`delete`] and the clauses of [`Delete`], rendered
//! as Drizzle's `PgDialect.buildDeleteQuery` does, and run when awaited if
//! it was started from a [`Session`].

use core::future::{Future, IntoFuture};
use core::marker::PhantomData;
use core::pin::Pin;

use crate::comment::QueryComment;
use crate::cte::WithClause;
use crate::row_count::{at_most_one, exactly_one};
use crate::sql::SqlWriter;
use crate::write_clauses::{DeleteClauses, Returning};
use crate::write_condition::WriteCondition;
use crate::{Condition, FromRow, Selection, Session, StoredTable, Table, TableInfo, Value};

/// Starts a delete from `table` that is only rendered, never run.
///
/// As with [`select`](crate::select()), this builds SQL without a database,
/// for [`Delete::to_sql`]. To run a delete, start it from a database with
/// [`Session::delete`].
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
/// let (sql, params) = delete(users).where_(eq(users.id, 1)).to_sql();
/// assert_eq!(sql, r#"delete from "users" where "users"."id" = $1"#);
/// assert_eq!(params, [Value::I32(1)]);
/// ```
pub fn delete<T: StoredTable>(table: T) -> Delete<T> {
    Delete::new((), table)
}

/// A delete from table `T`. Without [`where_`](Self::where_) it deletes
/// every row, as in Drizzle.
///
/// `D` is the database the delete runs on, as for [`Select`](crate::Select).
/// Awaiting a delete started with [`Session::delete`] runs it and returns
/// the number of rows deleted.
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
#[derive(Debug, Clone)]
#[must_use = "a query does nothing until it is awaited or rendered with `to_sql`"]
pub struct Delete<T, D = ()> {
    database: D,
    clauses: DeleteClauses,
    table: PhantomData<fn() -> T>,
}

impl<T: Table, D> Delete<T, D> {
    pub(crate) fn new(database: D, _table: T) -> Self {
        Self {
            database,
            clauses: DeleteClauses {
                with: WithClause::default(),
                table: TableInfo::of::<T>(),
                where_: WriteCondition::EveryRow,
                returning: Returning::Nothing,
                comment: QueryComment::default(),
            },
            table: PhantomData,
        }
    }

    /// Adds the CTEs. One that got an empty condition can match more rows to
    /// delete, so it refuses the delete as an empty `where_` does.
    pub(crate) fn with_ctes(mut self, with: WithClause) -> Self {
        if with.has_empty_condition() {
            self.clauses.where_ = WriteCondition::Empty;
        }
        self.clauses.with = with;
        self
    }

    pub(crate) fn into_clauses(self) -> DeleteClauses {
        self.clauses
    }

    /// Deletes only the rows that match `condition`, over columns of the
    /// table. Without one, every row is deleted. A second call joins its
    /// condition to the first with [`and`](crate::and), as for
    /// [`Select::where_`](crate::Select::where_).
    ///
    /// An empty condition, such as `and` of no filters, is an error when the
    /// delete is awaited
    /// ([`QueryError::EmptyCondition`](crate::QueryError::EmptyCondition)),
    /// also next to a call with a real one, so a missing filter never deletes
    /// more rows than intended. An empty condition in a subquery of `condition`
    /// or in a CTE counts too.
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
    /// let (sql, _) = delete(users).where_(gt(users.id, 10)).to_sql();
    /// assert_eq!(sql, r#"delete from "users" where "users"."id" > $1"#);
    /// ```
    pub fn where_(mut self, condition: Condition<T>) -> Self {
        self.clauses.where_ = self.clauses.where_.and(condition);
        self
    }

    /// Puts a comment at the end of the delete, for Postgres's logs and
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
    /// let (sql, _) = delete(users).comment("cleanup").to_sql();
    /// assert_eq!(sql, r#"delete from "users" /*cleanup*/"#);
    /// ```
    pub fn comment(mut self, comment: impl Into<QueryComment>) -> Self {
        self.clauses.comment = comment.into();
        self
    }

    /// Returns the deleted rows, every column decoded into the table's
    /// struct: `returning "id", "name"`.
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
    /// let (sql, _) = delete(users).returning().to_sql();
    /// assert_eq!(sql, r#"delete from "users" returning "id", "name""#);
    /// ```
    pub fn returning(self) -> DeleteReturning<T, T::Row, D> {
        DeleteReturning::new(self, Returning::EveryColumn)
    }

    /// Returns only the listed columns or [`sql!`](crate::sql!) expressions
    /// of the deleted rows, each row decoded into a tuple of their values,
    /// as [`Insert::returning_columns`](crate::Insert::returning_columns)
    /// does.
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
    /// let query: DeleteReturning<UserTable, (String,)> =
    ///     delete(users).where_(eq(users.id, 1)).returning_columns((users.name,));
    /// let (sql, _) = query.to_sql();
    /// assert_eq!(sql, r#"delete from "users" where "users"."id" = $1 returning "name""#);
    /// ```
    pub fn returning_columns<C, I>(self, columns: C) -> DeleteReturning<T, C::Row, D>
    where
        C: Selection<T, I, Row: FromRow>,
    {
        DeleteReturning::new(self, Returning::Columns(columns.into_sql()))
    }

    /// Renders the delete: the SQL text with `$1`, `$2` and so on for the
    /// parameters, and the parameters in that order. Touches no database. After
    /// an empty condition the text has nothing after `where`, which Postgres
    /// rejects.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(schema = "shop", name = "orders")]
    /// struct Order {
    ///     id: i64,
    /// }
    ///
    /// let (sql, params) = delete(orders).where_(eq(orders.id, 7)).to_sql();
    /// assert_eq!(sql, r#"delete from "shop"."orders" where "shop"."orders"."id" = $1"#);
    /// assert_eq!(params, [Value::I64(7)]);
    /// ```
    #[must_use]
    pub fn to_sql(&self) -> (String, Vec<Value>) {
        let mut writer = SqlWriter::new();
        self.clauses.write_sql(&mut writer);
        writer.into_owned()
    }
}

/// A delete from table `T` that returns the deleted rows, each decoded into
/// `R`: the table's struct, from [`Delete::returning`], or a tuple of
/// values, from [`Delete::returning_columns`].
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
/// async fn remove<D: Session>(db: &D, id: i32) -> Result<Vec<User>, D::Error> {
///     db.delete(users).where_(eq(users.id, id)).returning().await
/// }
/// ```
#[derive(Debug, Clone)]
#[must_use = "a query does nothing until it is awaited or rendered with `to_sql`"]
pub struct DeleteReturning<T, R, D = ()> {
    database: D,
    clauses: DeleteClauses,
    types: PhantomData<fn() -> (T, R)>,
}

impl<T: Table, R, D> DeleteReturning<T, R, D> {
    fn new(delete: Delete<T, D>, returning: Returning) -> Self {
        let mut clauses = delete.clauses;
        clauses.returning = returning;
        Self {
            database: delete.database,
            clauses,
            types: PhantomData,
        }
    }

    pub(crate) fn into_clauses(self) -> DeleteClauses {
        self.clauses
    }

    /// Renders the delete with its `returning` list. Touches no database.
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
    /// let (sql, params) = delete(users).where_(eq(users.id, 1)).returning().to_sql();
    /// assert_eq!(sql, r#"delete from "users" where "users"."id" = $1 returning "id""#);
    /// assert_eq!(params, [Value::I32(1)]);
    /// ```
    #[must_use]
    pub fn to_sql(&self) -> (String, Vec<Value>) {
        let mut writer = SqlWriter::new();
        self.clauses.write_sql(&mut writer);
        writer.into_owned()
    }
}

impl<T, R, D> DeleteReturning<T, R, &D>
where
    T: Table,
    R: FromRow + Send,
    D: Session,
{
    /// Runs the delete and returns the only deleted row. No row is
    /// [`QueryError::NoRow`](crate::QueryError::NoRow), and several are
    /// [`QueryError::TooManyRows`](crate::QueryError::TooManyRows).
    ///
    /// The rows are counted after the delete ran, so an error does not undo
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
    /// async fn remove<D: Session>(db: &D, id: i32) -> Result<User, D::Error> {
    ///     db.delete(users).where_(eq(users.id, id)).returning().one().await
    /// }
    /// ```
    pub async fn one(self) -> Result<R, D::Error> {
        Ok(exactly_one(self.await?)?)
    }

    /// Runs the delete and returns the only deleted row, or `None` without one.
    /// Several rows are
    /// [`QueryError::TooManyRows`](crate::QueryError::TooManyRows), which, as
    /// with [`one`](Self::one), does not undo the delete.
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
    /// async fn remove<D: Session>(db: &D, id: i32) -> Result<Option<User>, D::Error> {
    ///     db.delete(users).where_(eq(users.id, id)).returning().optional().await
    /// }
    /// ```
    pub async fn optional(self) -> Result<Option<R>, D::Error> {
        Ok(at_most_one(self.await?)?)
    }
}

/// Awaiting a delete started from a database runs it and returns the
/// number of rows deleted. The future is boxed and `Send`, as for
/// every builder of a [`Session`].
impl<'a, T, D> IntoFuture for Delete<T, &'a D>
where
    T: Table + 'a,
    D: Session,
{
    type Output = Result<u64, D::Error>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send + 'a>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let (sql, params) = self.clauses.to_query()?.ready_to_send()?;
            self.database.execute_raw(&sql, &params).await
        })
    }
}

/// Awaiting a delete with `returning` runs it and returns the deleted rows.
impl<'a, T, R, D> IntoFuture for DeleteReturning<T, R, &'a D>
where
    T: Table + 'a,
    R: FromRow + Send + 'a,
    D: Session,
{
    type Output = Result<Vec<R>, D::Error>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send + 'a>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let (sql, params) = self.clauses.to_query()?.ready_to_send()?;
            self.database.query_raw(&sql, &params).await
        })
    }
}
