//! The select builder: [`select`], [`SelectBuilder::from`] and the clauses of
//! [`Select`], rendered as Drizzle's `PgDialect.buildSelectQuery` does, and
//! run with [`Select::all`], [`Select::one`], [`Select::optional`] or
//! [`Select::stream`] if it was started from a [`Session`].

use core::marker::PhantomData;

use crate::comment::QueryComment;
use crate::cte::WithClause;
use crate::distinct::Distinct;
use crate::join::push_join;
use crate::row_count::{at_most_one, exactly_one};
use crate::select_clauses::SelectClauses;
use crate::select_row::{query_rows, stream_rows};
use crate::sql::SqlWriter;
use crate::type_rules::{ListInScope, OneSelect, RowLimit};
use crate::{
    ColumnList, Condition, FromItem, FromSet, GroupKeys, RowLock, RowStream, Session, SortKeys,
    Sql, Value, and,
};

/// Starts a select query that is only rendered, never run.
///
/// This is Drizzle's `QueryBuilder`: it builds SQL without a database, for
/// [`Select::to_sql`]. To run a query, start it from a database instead,
/// with [`Session::select`].
///
/// `columns` is `()` for whole rows, or a tuple such as `(users.id, users.name)`:
/// see [`ColumnList`].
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
/// let (sql, params) = select(()).from(users).to_sql();
/// assert_eq!(sql, r#"select "id", "name" from "users""#);
/// assert!(params.is_empty());
///
/// let (sql, _) = select((users.name,)).from(users).to_sql();
/// assert_eq!(sql, r#"select "name" from "users""#);
/// ```
pub fn select<C: ColumnList>(columns: C) -> SelectBuilder<(), C> {
    SelectBuilder::new((), columns)
}

/// A select query that still needs its table. Created by [`select`] or
/// [`select_distinct`](crate::select_distinct), or by [`Session::select`] or
/// [`Session::select_distinct`] with the database `D` it will run on. `C` is the
/// type of its [column list](ColumnList).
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
/// let builder: SelectBuilder = select(());
/// let query: Select<UserTable> = builder.from(users);
/// ```
#[derive(Debug, Clone)]
#[must_use = "a select needs `.from(table)`"]
pub struct SelectBuilder<D = (), C = ()> {
    database: D,
    /// What comes before `from`, and nothing else yet.
    clauses: SelectClauses,
    list: PhantomData<fn() -> C>,
}

impl<D, C: ColumnList> SelectBuilder<D, C> {
    pub(crate) fn new(database: D, columns: C) -> Self {
        let columns = columns.into_sql();
        Self {
            database,
            clauses: SelectClauses {
                columns: (!columns.is_empty()).then_some(columns),
                ..SelectClauses::default()
            },
            list: PhantomData,
        }
    }
}

impl<D, C> SelectBuilder<D, C> {
    /// Makes this a `select distinct`.
    pub(crate) fn distinct(mut self) -> Self {
        self.clauses.distinct = Distinct::Rows;
        self
    }

    pub(crate) fn with_ctes(mut self, with: WithClause) -> Self {
        self.clauses.with = with;
        self
    }

    /// Sets the table to select from, or the [subquery](Select::as_) or
    /// [CTE](crate::cte()).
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
    /// let (sql, _) = select(()).from(orders).to_sql();
    /// assert_eq!(sql, r#"select "id" from "shop"."orders""#);
    /// ```
    pub fn from<F: FromItem>(mut self, item: F) -> Select<F::Table, D, C> {
        item.append_to(&mut self.clauses.from);
        self.clauses.tables = <F::Table as FromSet>::TABLES;
        Select::from_clauses(self.database, self.clauses)
    }
}

/// A select query from the FROM set `S`, built clause by clause.
///
/// `S` is the table passed to [`SelectBuilder::from`], or a tuple of tables
/// after joins such as [`left_join`](Select::left_join) (see [`FromSet`]).
/// Conditions and sort keys must use columns of those tables, or the query
/// does not compile.
///
/// `D` is the database the query runs on. A query started with
/// [`Session::select`] holds a reference to its database and runs with
/// [`all`](Select::all), [`one`](Select::one) or
/// [`optional`](Select::optional). A query started with [`select`] has
/// `D = ()` and can only be rendered with [`Select::to_sql`].
///
/// `C` is the type of the [column list](ColumnList): `()`, the default, for
/// whole rows, or the tuple of the listed columns and expressions. After a set
/// operator such as [`union`](Select::union) it is
/// [`Combined`](crate::Combined), and after [`with_many`](Select::with_many)
/// [`WithMany`](crate::WithMany). A function that returns a query with a list
/// names the columns, `Select<UserTable, (), (Column<UserTable, i32>,)>`.
/// [`ListInScope`] says what the rows decode into.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "orders")]
/// struct Order {
///     id: i64,
///     total_cents: i64,
/// }
///
/// let (sql, params) = select(())
///     .from(orders)
///     .where_(gt(orders.total_cents, 1000))
///     .order_by(desc(orders.id))
///     .limit(10)
///     .to_sql();
/// assert_eq!(
///     sql,
///     r#"select "id", "total_cents" from "orders" where "orders"."total_cents" > $1 order by "orders"."id" desc limit $2"#
/// );
/// assert_eq!(params, [Value::I64(1000), Value::I64(10)]);
/// ```
#[derive(Debug, Clone)]
#[must_use = "a query does nothing until it runs with `all`, `one` or `optional`, or is rendered with `to_sql`"]
pub struct Select<S, D = (), C = ()> {
    database: D,
    clauses: SelectClauses,
    types: PhantomData<fn() -> (S, C)>,
}

impl<S, D, C> Select<S, D, C> {
    /// Adds `<kind> join <item> on <condition>` and moves the query to the
    /// FROM set `J`, which the public join methods pick.
    pub(crate) fn join<J: FromSet>(
        mut self,
        kind: &'static str,
        item: impl FromItem,
        on: Option<Sql>,
    ) -> Select<J, D, C> {
        push_join(&mut self.clauses.from, kind, item, on);
        self.clauses.tables = J::TABLES;
        Select::from_clauses(self.database, self.clauses)
    }

    /// A query with these clauses. The caller picks the FROM set `S` and the
    /// column list `C` that match them.
    pub(crate) fn from_clauses(database: D, clauses: SelectClauses) -> Self {
        Self {
            database,
            clauses,
            types: PhantomData,
        }
    }

    /// `(self) <operator> (right)`, whose rows are `R`, which the public set
    /// operator methods pick.
    pub(crate) fn combine<R>(
        self,
        operator: &'static str,
        right: SelectClauses,
    ) -> Select<S, D, R> {
        Select::from_clauses(self.database, self.clauses.combine(operator, right))
    }

    /// The query with one more list of rows in each row, those of `children`. The
    /// caller picks the column list `L` that says so.
    pub(crate) fn with_nested_list<L>(mut self, children: SelectClauses) -> Select<S, D, L> {
        self.clauses.nested_lists.push_text(", array");
        self.clauses.nested_lists.push_subquery(children);
        Select::from_clauses(self.database, self.clauses)
    }

    /// The clauses alone, for a query that contains this one.
    pub(crate) fn into_clauses(self) -> SelectClauses {
        self.clauses
    }

    /// The query in parentheses, for an expression of another query.
    pub(crate) fn into_subquery(self) -> Sql {
        let mut sql = Sql::default();
        sql.push_subquery(self.clauses);
        sql
    }
}

impl<S: FromSet, D, C> Select<S, D, C> {
    pub(crate) fn with_distinct(mut self, distinct: Distinct) -> Self {
        self.clauses.distinct = distinct;
        self
    }

    /// Keeps only the rows that match `condition`. A second call joins its
    /// condition to the first with [`and`](crate::and), so an earlier filter
    /// always holds. For alternatives, pass one [`or`](crate::or). An empty
    /// condition, such as `and` of none, adds nothing.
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
    /// let (sql, params) = select(()).from(users).where_(eq(users.id, 1)).to_sql();
    /// assert_eq!(sql, r#"select "id" from "users" where "users"."id" = $1"#);
    /// assert_eq!(params, [Value::I32(1)]);
    ///
    /// let (sql, _) = select(())
    ///     .from(users)
    ///     .where_(gt(users.id, 1))
    ///     .where_(lt(users.id, 9))
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"select "id" from "users" where (("users"."id" > $1) and ("users"."id" < $2))"#
    /// );
    /// ```
    pub fn where_(mut self, condition: Condition<S>) -> Self
    where
        C: OneSelect,
    {
        self.clauses.got_empty_condition |= condition.is_empty();
        self.clauses.where_ = join_with_and(self.clauses.where_, condition);
        self
    }

    /// Makes one row of all the rows that are equal in the keys: a column, a
    /// [`sql!`](crate::sql!) expression, or a tuple of these (see
    /// [`GroupKeys`]). The [column list](ColumnList) then has the keys and the
    /// [aggregates](crate::count) of each group. A second call replaces every
    /// key of the first, as in Drizzle.
    ///
    /// Postgres rejects a listed column that is neither a key nor in an
    /// aggregate, unless the keys contain its table's primary key.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "orders")]
    /// struct Order {
    ///     id: i64,
    ///     status: String,
    /// }
    ///
    /// let query = select((orders.status, count()))
    ///     .from(orders)
    ///     .group_by(orders.status);
    /// assert_eq!(
    ///     query.to_sql().0,
    ///     r#"select "status", count(*) from "orders" group by "orders"."status""#
    /// );
    /// ```
    pub fn group_by<I>(mut self, keys: impl GroupKeys<S, I>) -> Self
    where
        C: OneSelect,
    {
        self.clauses.group_by = Sql::default();
        keys.append_to(&mut self.clauses.group_by);
        self
    }

    /// Keeps only the groups that match `condition`, which can use
    /// aggregates such as [`count()`](crate::count). It filters after
    /// [`group_by`](Self::group_by), where [`where_`](Self::where_) filters
    /// the rows before it.
    ///
    /// As in `where_`, a second call joins its condition to the first with
    /// [`and`](crate::and), and an empty condition adds nothing.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "orders")]
    /// struct Order {
    ///     customer_id: i64,
    ///     total_cents: i32,
    /// }
    ///
    /// let (sql, params) = select((orders.customer_id,))
    ///     .from(orders)
    ///     .group_by(orders.customer_id)
    ///     .having(and([gt(count(), 3), gt(sum(orders.total_cents), Some(1000))]))
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"select "customer_id" from "orders" group by "orders"."customer_id" having ((count(*) > $1) and (sum("orders"."total_cents") > $2))"#
    /// );
    /// assert_eq!(params, [Value::I64(3), Value::I64(1000)]);
    /// ```
    pub fn having(mut self, condition: Condition<S>) -> Self
    where
        C: OneSelect,
    {
        self.clauses.got_empty_condition |= condition.is_empty();
        self.clauses.having = join_with_and(self.clauses.having, condition);
        self
    }

    /// Sorts the rows by one key or several: a column, a
    /// [`sql!`](crate::sql!) expression, [`asc`](crate::asc) or
    /// [`desc`](crate::desc) of one, a tuple of these, or a `Vec` built at
    /// run time (see [`SortKeys`]). A second call replaces every key of the
    /// first, as in Drizzle. After a set operator, a key can only be a name of
    /// the first side's list: see [`union`](Self::union).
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
    /// let (sql, _) = select(()).from(users).order_by(desc(users.id)).to_sql();
    /// assert_eq!(sql, r#"select "id", "name" from "users" order by "users"."id" desc"#);
    ///
    /// let (sql, _) = select(()).from(users).order_by((users.name, desc(users.id))).to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"select "id", "name" from "users" order by "users"."name", "users"."id" desc"#
    /// );
    ///
    /// let without_case = sql!(String, "lower({})", users.name);
    /// let (sql, _) = select(()).from(users).order_by(without_case).to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"select "id", "name" from "users" order by lower("users"."name")"#
    /// );
    /// ```
    pub fn order_by<I>(mut self, keys: impl SortKeys<S, I>) -> Self {
        self.clauses.order_by = Sql::default();
        keys.append_to(&mut self.clauses.order_by);
        if self.clauses.set_operation.is_some() {
            // The combined rows have column names, but no tables.
            self.clauses.order_by.unqualify_columns();
        }
        self
    }

    /// Sets `limit`, sent as a parameter: an `i64`, or a
    /// [placeholder](crate::Placeholder) of one in a prepared query. A negative
    /// limit is not rejected here: Postgres rejects it when the query runs, as in
    /// Drizzle.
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
    /// let (sql, params) = select(()).from(users).limit(10).to_sql();
    /// assert_eq!(sql, r#"select "id" from "users" limit $1"#);
    /// assert_eq!(params, [Value::I64(10)]);
    /// ```
    pub fn limit(mut self, limit: impl RowLimit) -> Self {
        self.clauses.limit = Some(limit.into_param());
        self
    }

    /// Sets `offset`, sent as a parameter: the number of rows to skip, an `i64`
    /// or a [placeholder](crate::Placeholder) of one in a prepared query. Pair it
    /// with [`order_by`](Self::order_by), or the rows skipped are
    /// arbitrary. A negative offset is not rejected here: Postgres rejects it
    /// when the query runs.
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
    /// let (sql, params) = select(()).from(users).order_by(users.id).limit(10).offset(20).to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"select "id" from "users" order by "users"."id" limit $1 offset $2"#
    /// );
    /// assert_eq!(params, [Value::I64(10), Value::I64(20)]);
    /// ```
    pub fn offset(mut self, offset: impl RowLimit) -> Self {
        self.clauses.offset = Some(offset.into_param());
        self
    }

    /// Locks the rows that the query returns until the transaction ends, so
    /// that no other transaction changes them in between. See [`RowLock`] for
    /// the kinds of lock.
    ///
    /// Run the query in a transaction. Outside of one, Postgres releases the
    /// locks as soon as the query ends.
    ///
    /// A second call adds a second lock, for example a weaker one on another
    /// table. When both cover a table, Postgres uses the stronger one.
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
    /// let (sql, _) = select(())
    ///     .from(users)
    ///     .limit(10)
    ///     .for_(RowLock::update().skip_locked())
    ///     .to_sql();
    /// assert_eq!(sql, r#"select "id" from "users" limit $1 for update skip locked"#);
    /// ```
    pub fn for_<W>(mut self, lock: RowLock<S, W>) -> Self
    where
        C: OneSelect,
    {
        self.clauses.locks.append(lock.into_sql());
        self
    }

    /// Puts a comment at the end of the query, for Postgres's logs and
    /// monitoring: a text, or a list of keys and values (see
    /// [`QueryComment`]). A second call replaces the first.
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
    /// let (sql, _) = select(()).from(users).comment([("route", "/users")]).to_sql();
    /// assert_eq!(sql, r#"select "id" from "users" /*route='%2Fusers'*/"#);
    /// ```
    pub fn comment(mut self, comment: impl Into<QueryComment>) -> Self {
        self.clauses.comment = comment.into();
        self
    }

    /// Renders the query: the SQL text with `$1`, `$2` and so on for the
    /// parameters, and the parameters in that order. Touches no database.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     name: String,
    /// }
    ///
    /// let (sql, params) = select(()).from(users).where_(eq(users.name, "John")).to_sql();
    /// assert_eq!(sql, r#"select "name" from "users" where "users"."name" = $1"#);
    /// assert_eq!(params, [Value::Text("John".to_owned())]);
    /// ```
    #[must_use]
    pub fn to_sql<I>(&self) -> (String, Vec<Value>)
    where
        C: ListInScope<S, I>,
    {
        let mut writer = SqlWriter::new();
        self.clauses.write_sql(&mut writer);
        writer.into_owned()
    }
}

/// The condition of a clause after one more call: `earlier` and `condition`,
/// or `None` when both are empty.
fn join_with_and<S>(earlier: Option<Sql>, condition: Condition<S>) -> Option<Sql> {
    let earlier = earlier.map(Condition::new);
    and(earlier.into_iter().chain([condition])).into_sql()
}

impl<'a, S: FromSet, D: Session, C> Select<S, &'a D, C> {
    /// Runs the query and returns every row, decoded into the table's struct,
    /// into a tuple of structs after joins, or into a tuple of values for a
    /// [column list](ColumnList). For a query of at most one row, use
    /// [`one`](Self::one) or [`optional`](Self::optional).
    ///
    /// The future is `Send`, so a query can run inside `tokio::spawn`.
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
    /// async fn newest<D: Session>(db: &D) -> Result<Vec<User>, D::Error> {
    ///     db.select(()).from(users).order_by(desc(users.id)).limit(10).all().await
    /// }
    /// ```
    pub async fn all<I>(self) -> Result<Vec<C::Row>, D::Error>
    where
        C: ListInScope<S, I, Row: Send>,
    {
        let (sql, params) = self.clauses.to_query()?.ready_to_send()?;
        query_rows::<S, C::Rows, D>(self.database, &sql, &params).await
    }

    /// Runs the query and returns its only row. No row is
    /// [`QueryError::NoRow`](crate::QueryError::NoRow), and several are
    /// [`QueryError::TooManyRows`](crate::QueryError::TooManyRows).
    ///
    /// The SQL is the same as for [`all`](Self::all), so every matching row is
    /// read before they are counted. Filter by a unique column, or add
    /// [`limit(1)`](Self::limit) to take the first of several rows.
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
    /// async fn by_id<D: Session>(db: &D, id: i32) -> Result<User, D::Error> {
    ///     db.select(()).from(users).where_(eq(users.id, id)).one().await
    /// }
    /// ```
    pub async fn one<I>(self) -> Result<C::Row, D::Error>
    where
        C: ListInScope<S, I, Row: Send>,
    {
        Ok(exactly_one(self.all().await?)?)
    }

    /// Runs the query and returns its only row, or `None` without one.
    /// Several rows are
    /// [`QueryError::TooManyRows`](crate::QueryError::TooManyRows). As with
    /// [`one`](Self::one), every matching row is read.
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
    /// async fn find<D: Session>(db: &D, id: i32) -> Result<Option<User>, D::Error> {
    ///     db.select(()).from(users).where_(eq(users.id, id)).optional().await
    /// }
    /// ```
    pub async fn optional<I>(self) -> Result<Option<C::Row>, D::Error>
    where
        C: ListInScope<S, I, Row: Send>,
    {
        Ok(at_most_one(self.all().await?)?)
    }

    /// Runs the query and returns its rows one by one, for a result that is too
    /// large for the `Vec` of [`all`](Self::all). It is Drizzle's `.iterator()`,
    /// which Drizzle has only for other databases. An error of the query can come
    /// from `stream` or from a later row.
    ///
    /// The stream holds a connection until `try_next` returns `None`.
    /// [`RowStream`] says what that means for other queries, and what happens to a
    /// stream that is dropped earlier.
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
    /// async fn print_names<D: Session>(db: &D) -> Result<(), D::Error> {
    ///     let mut names = db.select((users.name,)).from(users).stream().await?;
    ///     while let Some((name,)) = names.try_next().await? {
    ///         println!("{name}");
    ///     }
    ///     Ok(())
    /// }
    /// ```
    pub async fn stream<I>(self) -> Result<RowStream<'a, C::Row, D::Error>, D::Error>
    where
        S: 'static,
        C: ListInScope<S, I, Row: Send, Rows: 'static>,
    {
        let (sql, params) = self.clauses.to_query()?.ready_to_send()?;
        stream_rows::<S, C::Rows, D>(self.database, &sql, &params).await
    }
}
