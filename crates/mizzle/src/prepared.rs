//! [`Prepared`]: a query that is rendered once and runs many times, Drizzle's
//! `.prepare()`.
//!
//! 1. `prepare`, on every builder that can run, renders the query. The methods
//!    are all in this file.
//! 2. [`Prepared::execute`] puts the values of a run in the place of the
//!    [placeholders](crate::Placeholder) and sends the query.
//! 3. [`PreparedQuery`] says for each builder what comes back.

use core::fmt;
use core::future::Future;
use core::marker::PhantomData;

use crate::execute::{query_rows_by_name, stream_rows_by_name};
use crate::row_count::{at_most_one, exactly_one};
use crate::select_row::{query_rows, stream_rows};
use crate::sql::Query;
use crate::type_rules::{ListInScope, NoOuterTables};
use crate::{
    Delete, DeleteReturning, Execute, ExecuteRows, Expr, FromRow, FromSet, Insert, InsertReturning,
    ParamRef, Placeholders, QueryError, RowStream, Select, SelectRow, Session, Table, TableCount,
    Update, UpdateReturning, Value,
};

/// A query that is rendered once and runs many times, Drizzle's `.prepare()`.
///
/// `P` is the struct with the values of each run (see
/// [`Placeholders`](derive@crate::Placeholders)), or `()` when the query has no
/// placeholders. `Q` is the query without its database, such as
/// `Select<UserTable>` or `Insert<UserTable>`.
///
/// It is not tied to a database: the same value runs on a pool and in a
/// transaction, and can live in a struct or a `static`. A query without
/// `prepare` is prepared in Postgres too, once per connection. `prepare` saves
/// building its SQL text again, less than a microsecond for a small query.
///
/// ```no_run
/// use std::sync::LazyLock;
///
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
/// }
///
/// #[derive(Placeholders)]
/// struct UsersPage {
///     min_id: i32,
///     limit: i64,
/// }
///
/// static USERS_PAGE: LazyLock<Prepared<UsersPage, Select<UserTable>>> = LazyLock::new(|| {
///     let input = UsersPage::placeholders();
///     select(())
///         .from(users)
///         .where_(gt(users.id, input.min_id))
///         .order_by(users.id)
///         .limit(input.limit)
///         .prepare()
/// });
///
/// async fn page_after<D: Session>(db: &D, min_id: i32) -> Result<Vec<User>, D::Error> {
///     USERS_PAGE.execute(db, UsersPage { min_id, limit: 10 }).await
/// }
/// ```
///
/// # Errors
///
/// `prepare` itself does not fail. A query that would be refused when it runs,
/// such as a delete with an empty condition, is refused by each run. So is one
/// with a placeholder of another struct than `P`, as
/// [`QueryError::MissingPlaceholderValue`].
///
/// # Values from a function
///
/// `prepare` calls the
/// [`on_update_fn`](derive@crate::Table#values-from-a-function) of the columns
/// that an update does not set, once, as in Drizzle. Every run then writes the
/// same value, and an insert repeats that of a `default_fn` too. For a time or an
/// id that must be new, set the column to a placeholder, or let the function
/// return SQL such as `sql!("now()")`.
#[must_use = "a prepared query does nothing until `execute`, `one`, `optional` or `stream` runs it"]
pub struct Prepared<P, Q> {
    /// `None` for an insert without rows, which does not run.
    template: Result<Option<Template>, QueryError>,
    types: PhantomData<fn(P) -> Q>,
}

/// The rendered query. Its parameters hold [`Value::Placeholder`] where a run
/// gives the value.
#[derive(Debug, Clone)]
struct Template {
    sql: String,
    params: Vec<Value>,
}

impl Template {
    fn new(query: Query<'_>) -> Self {
        let (sql, params) = query.into_owned();
        Self { sql, params }
    }

    /// The parameters of one run, with `values`, those of a `P`, in the place of
    /// the placeholders. Refuses a placeholder that is not a field of `P`.
    fn fill<'a, P: Placeholders>(
        &'a self,
        values: &'a [Value],
    ) -> Result<Vec<ParamRef<'a>>, QueryError> {
        let fill_one = |param: &'a Value| {
            let Value::Placeholder(placeholder) = param else {
                return Ok(param.into());
            };
            let value = placeholder
                .index_in::<P>()
                .and_then(|index| values.get(index))
                .ok_or_else(|| placeholder.missing_value())?;
            let is_empty = matches!(value, Value::Array(elements) if elements.is_empty());
            if is_empty && placeholder.needs_elements() {
                return Err(QueryError::EmptyArray);
            }
            Ok(value.into())
        };
        self.params.iter().map(fill_one).collect()
    }
}

impl<P: Placeholders, Q> Prepared<P, Q> {
    fn new(query: Result<Option<Query<'_>>, QueryError>) -> Self {
        Self {
            template: query.map(|query| query.map(Template::new)),
            types: PhantomData,
        }
    }

    /// The rendered query, or `None` when there is nothing to run. Only an insert
    /// without rows is `None`.
    fn template(&self) -> Result<Option<&Template>, QueryError> {
        match &self.template {
            Ok(template) => Ok(template.as_ref()),
            Err(refused) => Err(*refused),
        }
    }

    /// Runs the query on `database`, a pool, a connection or a transaction, with
    /// `values` in the place of its placeholders. It returns what the query
    /// returns without `prepare`: every row of a select or a `returning`, or the
    /// number of rows that a write changed.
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
    /// #[derive(Placeholders)]
    /// struct Rename {
    ///     id: i32,
    ///     name: String,
    /// }
    ///
    /// async fn rename_all<D: Session>(db: &D, renames: Vec<Rename>) -> Result<(), D::Error> {
    ///     let input = Rename::placeholders();
    ///     let rename = update(users)
    ///         .set(users.name, input.name)
    ///         .where_(eq(users.id, input.id))
    ///         .prepare();
    ///     for values in renames {
    ///         let _changed: u64 = rename.execute(db, values).await?;
    ///     }
    ///     Ok(())
    /// }
    /// ```
    pub async fn execute<D: Session, I>(
        &self,
        database: &D,
        values: P,
    ) -> Result<Q::Output, D::Error>
    where
        Q: PreparedQuery<I>,
    {
        let Some(template) = self.template()? else {
            return Ok(Q::Output::default());
        };
        let values = values.into_values();
        let params = template.fill::<P>(&values)?;
        Q::run(database, &template.sql, &params).await
    }

    /// Runs the query and returns its only row, as [`Select::one`] does: no row
    /// is [`QueryError::NoRow`], and several are [`QueryError::TooManyRows`].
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
    /// #[derive(Placeholders)]
    /// struct ById {
    ///     id: i32,
    /// }
    ///
    /// struct Users {
    ///     by_id: Prepared<ById, Select<UserTable>>,
    /// }
    ///
    /// impl Users {
    ///     async fn get<D: Session>(&self, db: &D, id: i32) -> Result<User, D::Error> {
    ///         self.by_id.one(db, ById { id }).await
    ///     }
    /// }
    /// ```
    pub async fn one<D: Session, R: Send, I>(&self, database: &D, values: P) -> Result<R, D::Error>
    where
        Q: PreparedQuery<I, Output = Vec<R>>,
    {
        Ok(exactly_one(self.execute(database, values).await?)?)
    }

    /// Runs the query and returns its only row, or `None` without one, as
    /// [`Select::optional`] does. Several rows are [`QueryError::TooManyRows`].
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
    /// #[derive(Placeholders)]
    /// struct ById {
    ///     id: i32,
    /// }
    ///
    /// struct Users {
    ///     by_id: Prepared<ById, Select<UserTable>>,
    /// }
    ///
    /// impl Users {
    ///     async fn find<D: Session>(&self, db: &D, id: i32) -> Result<Option<User>, D::Error> {
    ///         self.by_id.optional(db, ById { id }).await
    ///     }
    /// }
    /// ```
    pub async fn optional<D: Session, R: Send, I>(
        &self,
        database: &D,
        values: P,
    ) -> Result<Option<R>, D::Error>
    where
        Q: PreparedQuery<I, Output = Vec<R>>,
    {
        Ok(at_most_one(self.execute(database, values).await?)?)
    }
}

impl<P: Placeholders, S: FromSet, C> Prepared<P, Select<S, (), C>> {
    /// Runs the query and returns its rows one by one, as [`Select::stream`] does.
    /// [`RowStream`] says what the stream does to its connection.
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
    /// #[derive(Placeholders)]
    /// struct After {
    ///     id: i32,
    /// }
    ///
    /// struct Users {
    ///     after: Prepared<After, Select<UserTable>>,
    /// }
    ///
    /// impl Users {
    ///     async fn print_after<D: Session>(&self, db: &D, id: i32) -> Result<(), D::Error> {
    ///         let mut rows = self.after.stream(db, After { id }).await?;
    ///         while let Some(user) = rows.try_next().await? {
    ///             println!("{}", user.name);
    ///         }
    ///         Ok(())
    ///     }
    /// }
    /// ```
    pub async fn stream<'a, D: Session, I>(
        &self,
        database: &'a D,
        values: P,
    ) -> Result<RowStream<'a, C::Row, D::Error>, D::Error>
    where
        S: 'static,
        C: ListInScope<S, I, Row: Send, Rows: 'static>,
    {
        let Some(template) = self.template()? else {
            return Ok(RowStream::empty());
        };
        let values = values.into_values();
        let params = template.fill::<P>(&values)?;
        stream_rows::<S, C::Rows, D>(database, &template.sql, &params).await
    }
}

impl<P: Placeholders, R: FromRow + Send> Prepared<P, ExecuteRows<R, ()>> {
    /// Runs the query and returns its rows one by one, as [`ExecuteRows::stream`]
    /// does.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// async fn sum<D: Session>(db: &D) -> Result<i64, D::Error> {
    ///     let numbers = db.execute(sql!("select generate_series(1::bigint, 1000000)"));
    ///     let numbers = numbers.rows::<(i64,)>().prepare();
    ///     let mut rows = numbers.stream(db, ()).await?;
    ///     let mut sum = 0;
    ///     while let Some((number,)) = rows.try_next().await? {
    ///         sum += number;
    ///     }
    ///     Ok(sum)
    /// }
    /// ```
    pub async fn stream<'a, D: Session>(
        &self,
        database: &'a D,
        values: P,
    ) -> Result<RowStream<'a, R, D::Error>, D::Error>
    where
        R: 'static,
    {
        let Some(template) = self.template()? else {
            return Ok(RowStream::empty());
        };
        let values = values.into_values();
        let params = template.fill::<P>(&values)?;
        stream_rows_by_name(database, &template.sql, &params).await
    }
}

// Written out because a derive would require `P` and `Q` to have the trait,
// which the phantom types do not need.
impl<P, Q> Clone for Prepared<P, Q> {
    fn clone(&self) -> Self {
        Self {
            template: self.template.clone(),
            types: PhantomData,
        }
    }
}

impl<P, Q> fmt::Debug for Prepared<P, Q> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Prepared")
            .field("template", &self.template)
            .finish()
    }
}

/// A query that [`Prepared`] can run, and what a run returns.
///
/// `I` is the marker of the [column list](ListInScope) of a select, and `()` for
/// every other query. It is inferred, user code never names it.
#[diagnostic::on_unimplemented(
    message = "the prepared query `{Self}` cannot run",
    label = "expected a query from `prepare`"
)]
pub trait PreparedQuery<I> {
    /// The rows, or the number of rows that a write changed. The default is what
    /// an insert without rows returns.
    type Output: Default + Send;

    /// Runs the rendered query on `database`.
    fn run<D: Session>(
        database: &D,
        sql: &str,
        params: &[ParamRef<'_>],
    ) -> impl Future<Output = Result<Self::Output, D::Error>> + Send;
}

impl<S: FromSet, D, C> Select<S, D, C> {
    /// Renders the query once, to run it many times with the values of a `P` in
    /// the place of its [placeholders](crate::Placeholder). See [`Prepared`].
    ///
    /// Drizzle's `.prepare(name)` takes a name for the statement. Here a
    /// connection finds the statement by its SQL text.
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
    /// #[derive(Placeholders)]
    /// struct ByIds {
    ///     ids: Vec<i32>,
    /// }
    ///
    /// let ids = ByIds::placeholders().ids;
    /// let by_ids: Prepared<ByIds, Select<UserTable>> =
    ///     select(()).from(users).where_(in_array(users.id, ids)).prepare();
    /// ```
    pub fn prepare<P: Placeholders, I>(self) -> Prepared<P, Select<S, (), C>>
    where
        S: FromSet<Outer: NoOuterTables>,
        C: ListInScope<S, I>,
    {
        Prepared::new(self.into_clauses().to_query().map(Some))
    }
}

impl<S, C, I> PreparedQuery<I> for Select<S, (), C>
where
    S: FromSet,
    C: ListInScope<S, I, Row: Send>,
{
    type Output = Vec<C::Row>;

    async fn run<D: Session>(
        database: &D,
        sql: &str,
        params: &[ParamRef<'_>],
    ) -> Result<Self::Output, D::Error> {
        query_rows::<S, C::Rows, D>(database, sql, params).await
    }
}

impl<T: Table, D> Insert<T, D> {
    /// Renders the insert once, to run it many times. See [`Prepared`], also for
    /// columns that a function fills.
    ///
    /// The struct of the table has a value for every column, so a row with
    /// placeholders is a [`PartialRow`](crate::PartialRow), or a tuple after
    /// [`columns`](crate::InsertBuilder::columns).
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
    /// #[derive(Placeholders)]
    /// struct NewUser {
    ///     name: String,
    /// }
    ///
    /// let row = PartialRow::new(users).set(users.name, NewUser::placeholders().name);
    /// let add: Prepared<NewUser, Insert<UserTable>> = insert(users).values(&row).prepare();
    /// ```
    pub fn prepare<P: Placeholders>(self) -> Prepared<P, Insert<T>> {
        Prepared::new(self.into_clauses().to_query())
    }
}

impl<T: Table> PreparedQuery<()> for Insert<T> {
    type Output = u64;

    async fn run<D: Session>(
        database: &D,
        sql: &str,
        params: &[ParamRef<'_>],
    ) -> Result<u64, D::Error> {
        database.execute_raw(sql, params).await
    }
}

impl<T: Table, R, D> InsertReturning<T, R, D> {
    /// Renders the insert once, to run it many times. See [`Insert::prepare`].
    pub fn prepare<P: Placeholders>(self) -> Prepared<P, InsertReturning<T, R>> {
        Prepared::new(self.into_clauses().to_query())
    }
}

impl<T: Table, R: FromRow + Send> PreparedQuery<()> for InsertReturning<T, R> {
    type Output = Vec<R>;

    async fn run<D: Session>(
        database: &D,
        sql: &str,
        params: &[ParamRef<'_>],
    ) -> Result<Vec<R>, D::Error> {
        database.query_raw(sql, params).await
    }
}

impl<T: Table, D, S: FromSet> Update<T, D, S> {
    /// Renders the update once, to run it many times. See [`Prepared`], also for
    /// columns that a function fills.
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
    /// #[derive(Placeholders)]
    /// struct Rename {
    ///     id: i32,
    ///     name: String,
    /// }
    ///
    /// let input = Rename::placeholders();
    /// let rename: Prepared<Rename, Update<UserTable>> = update(users)
    ///     .set(users.name, input.name)
    ///     .where_(eq(users.id, input.id))
    ///     .prepare();
    /// ```
    pub fn prepare<P: Placeholders>(self) -> Prepared<P, Update<T, (), S>> {
        Prepared::new(self.into_clauses().to_query().map(Some))
    }
}

impl<T: Table, S: FromSet> PreparedQuery<()> for Update<T, (), S> {
    type Output = u64;

    async fn run<D: Session>(
        database: &D,
        sql: &str,
        params: &[ParamRef<'_>],
    ) -> Result<u64, D::Error> {
        database.execute_raw(sql, params).await
    }
}

impl<T: Table, R, D, S: FromSet> UpdateReturning<T, R, D, S> {
    /// Renders the update once, to run it many times. See [`Update::prepare`].
    pub fn prepare<P: Placeholders>(self) -> Prepared<P, UpdateReturning<T, R, (), S>> {
        Prepared::new(self.into_clauses().to_query().map(Some))
    }
}

impl<T, R, S> PreparedQuery<()> for UpdateReturning<T, R, (), S>
where
    T: Table,
    S: FromSet,
    R: SelectRow<S, Row: Send>,
{
    type Output = Vec<R::Row>;

    async fn run<D: Session>(
        database: &D,
        sql: &str,
        params: &[ParamRef<'_>],
    ) -> Result<Self::Output, D::Error> {
        query_rows::<S, R, D>(database, sql, params).await
    }
}

impl<T: Table, D> Delete<T, D> {
    /// Renders the delete once, to run it many times. See [`Prepared`].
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
    /// #[derive(Placeholders)]
    /// struct ById {
    ///     id: i32,
    /// }
    ///
    /// let remove: Prepared<ById, Delete<UserTable>> = delete(users)
    ///     .where_(eq(users.id, ById::placeholders().id))
    ///     .prepare();
    /// ```
    pub fn prepare<P: Placeholders>(self) -> Prepared<P, Delete<T>> {
        Prepared::new(self.into_clauses().to_query().map(Some))
    }
}

impl<T: Table> PreparedQuery<()> for Delete<T> {
    type Output = u64;

    async fn run<D: Session>(
        database: &D,
        sql: &str,
        params: &[ParamRef<'_>],
    ) -> Result<u64, D::Error> {
        database.execute_raw(sql, params).await
    }
}

impl<T: Table, R, D> DeleteReturning<T, R, D> {
    /// Renders the delete once, to run it many times. See [`Delete::prepare`].
    pub fn prepare<P: Placeholders>(self) -> Prepared<P, DeleteReturning<T, R>> {
        Prepared::new(self.into_clauses().to_query().map(Some))
    }
}

impl<T: Table, R: FromRow + Send> PreparedQuery<()> for DeleteReturning<T, R> {
    type Output = Vec<R>;

    async fn run<D: Session>(
        database: &D,
        sql: &str,
        params: &[ParamRef<'_>],
    ) -> Result<Vec<R>, D::Error> {
        database.query_raw(sql, params).await
    }
}

impl<S: FromSet<Outer: NoOuterTables>, D> TableCount<S, D> {
    /// Renders the count once, to run it many times. See [`Prepared`].
    pub fn prepare<P: Placeholders>(self) -> Prepared<P, TableCount<S, ()>> {
        Prepared::new(self.into_clauses().to_query().map(Some))
    }
}

impl<S: FromSet> PreparedQuery<()> for TableCount<S, ()> {
    type Output = i64;

    async fn run<D: Session>(
        database: &D,
        sql: &str,
        params: &[ParamRef<'_>],
    ) -> Result<i64, D::Error> {
        let rows = <Select<S, (), (Expr<i64, S>,)>>::run(database, sql, params).await?;
        let (count,) = exactly_one(rows)?;
        Ok(count)
    }
}

impl<D> Execute<D> {
    /// Renders the query once, to run it many times. See [`Prepared`].
    pub fn prepare<P: Placeholders>(self) -> Prepared<P, Execute<()>> {
        Prepared::new(self.to_query().map(Some))
    }
}

impl PreparedQuery<()> for Execute<()> {
    type Output = u64;

    async fn run<D: Session>(
        database: &D,
        sql: &str,
        params: &[ParamRef<'_>],
    ) -> Result<u64, D::Error> {
        database.execute_raw(sql, params).await
    }
}

impl<R, D> ExecuteRows<R, D> {
    /// Renders the query once, to run it many times. See [`Prepared`].
    pub fn prepare<P: Placeholders>(self) -> Prepared<P, ExecuteRows<R, ()>> {
        Prepared::new(self.to_query().map(Some))
    }
}

impl<R: FromRow + Send> PreparedQuery<()> for ExecuteRows<R, ()> {
    type Output = Vec<R>;

    async fn run<D: Session>(
        database: &D,
        sql: &str,
        params: &[ParamRef<'_>],
    ) -> Result<Vec<R>, D::Error> {
        query_rows_by_name(database, sql, params).await
    }
}
