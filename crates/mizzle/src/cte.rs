//! CTEs, `with "name" as (<query>) ..`, Drizzle's `$with` and `with`
//! (`drizzle-orm/src/pg-core/dialect.ts:125`).
//!
//! 1. [`Select::as_cte`] makes a query a [`Cte`]. As for a subquery in FROM,
//!    a `#[table(subquery)]` struct describes its rows. Whole rows of a table
//!    are named by a [`CteAlias`](crate::CteAlias) of it. For an insert, an
//!    update or a delete, see `write_cte.rs`, and for a query written in
//!    [`sql!`](crate::sql!), `sql_cte.rs`.
//! 2. [`Session::with`](crate::Session::with), or [`with`] without a database,
//!    takes the CTEs and starts the query after them.
//! 3. [`cte`] reads one by its name, in `from`, in a join or in
//!    [`sql!`](crate::sql!).

use core::marker::PhantomData;

use crate::select_clauses::SelectClauses;
use crate::sql::SqlWriter;
use crate::type_rules::{CteTable, DescribesRows, ListInScope, Nested, NoOuterTables, SqlArg};
use crate::write_clauses::{DeleteClauses, InsertClauses, UpdateClauses};
use crate::{
    ColumnInfo, ColumnList, Delete, FromItem, FromSet, InsertBuilder, QueryError, Select,
    SelectBuilder, Sql, StoredTable, TableInfo, UpdateBuilder,
};

/// A query with a name, for [`Session::with`](crate::Session::with). Created by
/// [`Select::as_cte`], and by `as_cte` of an
/// [insert](crate::InsertReturning::as_cte), an
/// [update](crate::UpdateReturning::as_cte), a
/// [delete](crate::DeleteReturning::as_cte) or a query in
/// [`sql!`](crate::Expr::as_cte).
///
/// ```
/// use mizzle::Cte;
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
/// fn counted_orders() -> Cte {
///     select((orders.customer_id, count()))
///         .from(orders)
///         .group_by(orders.customer_id)
///         .as_cte(order_counts)
/// }
/// ```
#[derive(Debug, Clone, PartialEq)]
#[must_use = "a CTE does nothing until it is passed to `with`"]
pub struct Cte {
    name: &'static str,
    query: CteQuery,
}

/// The query of a CTE.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CteQuery {
    Select(SelectClauses),
    Insert(InsertClauses),
    Update(UpdateClauses),
    Delete(DeleteClauses),
    Sql(Sql),
}

impl CteQuery {
    /// Gives each listed expression without a name the one of its place in
    /// `columns`. A query written in `sql!` names its columns itself.
    fn name_unnamed_fields(&mut self, columns: &[ColumnInfo]) {
        match self {
            Self::Select(select) => select.name_unnamed_fields(columns),
            Self::Insert(insert) => insert.returning.name_unnamed_fields(columns),
            Self::Update(update) => update.returning.name_unnamed_fields(columns),
            Self::Delete(delete) => delete.returning.name_unnamed_fields(columns),
            Self::Sql(_) => {}
        }
    }

    /// Whether the query, or one inside it, got an empty condition.
    fn has_empty_condition(&self) -> bool {
        match self {
            Self::Select(select) => select.has_empty_condition(),
            Self::Insert(insert) => insert.has_empty_condition(),
            Self::Update(update) => update.where_.is_empty(),
            Self::Delete(delete) => delete.where_.is_empty(),
            Self::Sql(sql) => sql.has_unfiltered_subquery(),
        }
    }

    /// Whether conditions, its own or those of the CTEs beside it, can decide
    /// what the query writes.
    fn is_write(&self) -> bool {
        match self {
            Self::Select(_) => false,
            Self::Insert(_) | Self::Update(_) | Self::Delete(_) => true,
            Self::Sql(sql) => sql.has_write_word(),
        }
    }

    fn write_sql<'a>(&'a self, writer: &mut SqlWriter<'a>) {
        match self {
            Self::Select(select) => select.write_sql(writer),
            Self::Insert(insert) => insert.write_sql(writer),
            Self::Update(update) => update.write_sql(writer),
            Self::Delete(delete) => delete.write_sql(writer),
            Self::Sql(sql) => writer.push_sql(sql),
        }
    }
}

impl Cte {
    /// A CTE that queries read through the table type `T`, which names it and
    /// its columns.
    pub(crate) fn described_by<T: CteTable>(mut query: CteQuery) -> Self {
        query.name_unnamed_fields(T::COLUMNS);
        let (_, name) = TableInfo::of::<T>().qualifier();
        Self::new(name, query)
    }

    pub(crate) fn new(name: &'static str, query: CteQuery) -> Self {
        Self { name, query }
    }
}

/// The CTEs in front of a query, or none.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct WithClause {
    ctes: Vec<Cte>,
}

impl WithClause {
    /// Whether one of the queries got an empty condition, and so returns more
    /// rows than its author may expect.
    pub(crate) fn has_empty_condition(&self) -> bool {
        self.ctes.iter().any(|cte| cte.query.has_empty_condition())
    }

    /// Whether one of the CTEs is an insert, an update or a delete, or can be
    /// one because it is written in `sql!`.
    pub(crate) fn has_write(&self) -> bool {
        let is_write = |cte: &Cte| !matches!(cte.query, CteQuery::Select(_));
        self.ctes.iter().any(is_write)
    }

    /// Refuses the query after the CTEs, of any kind, when one of them is a
    /// write that a missing condition can make write more rows: its own
    /// condition, or that of a CTE it can read.
    pub(crate) fn refuse_unfiltered_write(&self) -> Result<(), QueryError> {
        let writes = self.ctes.iter().any(|cte| cte.query.is_write());
        if writes && self.has_empty_condition() {
            return Err(QueryError::EmptyCondition);
        }
        Ok(())
    }

    /// Appends `with "a" as (..), "b" as (..) `, or nothing without CTEs.
    pub(crate) fn write_sql<'a>(&'a self, writer: &mut SqlWriter<'a>) {
        for (index, cte) in self.ctes.iter().enumerate() {
            writer.push_str(if index == 0 { "with " } else { ", " });
            writer.push_identifier(cte.name);
            writer.push_str(" as (");
            cte.query.write_sql(writer);
            writer.push_str(")");
        }
        if !self.ctes.is_empty() {
            writer.push_str(" ");
        }
    }
}

impl<S: FromSet, D, C> Select<S, D, C> {
    /// Makes the query a CTE, Drizzle's `db.$with('name').as(query)`: a named
    /// query in front of another one, which can read it several times. Pass it
    /// to [`Session::with`](crate::Session::with), and read it with [`cte`].
    ///
    /// `table` names the CTE and its columns: the table value of a struct with
    /// `#[table(subquery)]`, whose fields have the types of the listed columns,
    /// in list order. The column names work as for [`as_`](Self::as_). Whole
    /// rows of a table need no struct of their own: name them with
    /// [`table.cte_alias::<Name>()`](crate::CteAlias).
    ///
    /// ```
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
    /// let counts = select((orders.customer_id, count()))
    ///     .from(orders)
    ///     .group_by(orders.customer_id)
    ///     .as_cte(order_counts);
    /// let average = sql!("(select avg({}) from {})", order_counts.orders, cte(order_counts));
    /// let (sql, _) = with([counts])
    ///     .select(())
    ///     .from(cte(order_counts))
    ///     .where_(gt(order_counts.orders, average))
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"with "order_counts" as (select "customer_id", count(*) as "orders" from "orders" group by "orders"."customer_id") select "order_counts"."customer_id", "order_counts"."orders" from "order_counts" where "order_counts"."orders" > (select avg("order_counts"."orders") from "order_counts")"#
    /// );
    /// ```
    ///
    /// Choose a name that no table of the query has. A CTE hides a table of the
    /// same name that has no `schema`: Postgres then reads the CTE in its place,
    /// without an error.
    ///
    /// The query can start from [`select`](crate::select()) or from a
    /// database: only the query after the CTEs runs.
    pub fn as_cte<T, I>(self, _table: T) -> Cte
    where
        S::Outer: NoOuterTables,
        C: ListInScope<S, I>,
        T: CteTable + DescribesRows<C::Row>,
    {
        Cte::described_by::<T>(CteQuery::Select(self.into_clauses()))
    }
}

/// Starts a query with CTEs that is only rendered, never run. To run one,
/// start it from a database with [`Session::with`](crate::Session::with).
///
/// A subquery can have CTEs of its own this way.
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
/// #[derive(Table)]
/// #[table(subquery, name = "newest")]
/// struct Newest {
///     id: i32,
/// }
///
/// let ten_newest = select((users.id,)).from(users).order_by(desc(users.id)).limit(10);
/// let (sql, _) = with([ten_newest.as_cte(newest)]).select(()).from(cte(newest)).to_sql();
/// assert_eq!(
///     sql,
///     r#"with "newest" as (select "id" from "users" order by "users"."id" desc limit $1) select "newest"."id" from "newest""#
/// );
/// ```
pub fn with(ctes: impl IntoIterator<Item = Cte>) -> With {
    With::new((), ctes)
}

/// CTEs that still need the query after them. Created by [`with`], or by
/// [`Session::with`](crate::Session::with) with the database `D` the query will
/// run on.
///
/// Each method starts a query as the one of the same name on
/// [`Session`](crate::Session) does.
///
/// An empty condition in a CTE, such as [`and`](crate::and) of no filters,
/// gives the CTE more rows. When a write can then change more rows, the query
/// is an error when it runs ([`QueryError::EmptyCondition`]). This holds for:
///
/// - an update or a delete after the CTEs,
/// - an insert after them that takes its rows from a query, or that has a
///   [`set_where`](crate::DoUpdate::set_where),
/// - every query, also a select, when one of the CTEs is such a write.
///
/// ```
/// use mizzle::With;
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
/// }
///
/// let no_ctes: With = with([]);
/// assert_eq!(no_ctes.select(()).from(users).to_sql().0, r#"select "id" from "users""#);
/// ```
#[derive(Debug, Clone)]
#[must_use = "CTEs need a query after them, such as `.select(..)`"]
pub struct With<D = ()> {
    database: D,
    clause: WithClause,
}

impl<D> With<D> {
    pub(crate) fn new(database: D, ctes: impl IntoIterator<Item = Cte>) -> Self {
        let ctes = ctes.into_iter().collect();
        Self {
            database,
            clause: WithClause { ctes },
        }
    }

    /// Starts a select that can read the CTEs, as
    /// [`Session::select`](crate::Session::select).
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
    /// #[derive(Table)]
    /// #[table(subquery, name = "ids")]
    /// struct Id {
    ///     id: i32,
    /// }
    ///
    /// let all = select((users.id,)).from(users).as_cte(ids);
    /// let (sql, _) = with([all]).select(()).from(cte(ids)).to_sql();
    /// assert!(sql.ends_with(r#") select "ids"."id" from "ids""#));
    /// ```
    pub fn select<C: ColumnList>(self, columns: C) -> SelectBuilder<D, C> {
        SelectBuilder::new(self.database, columns).with_ctes(self.clause)
    }

    /// Starts a `select distinct` that can read the CTEs, as
    /// [`Session::select_distinct`](crate::Session::select_distinct).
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
    /// #[derive(Table)]
    /// #[table(subquery, name = "names")]
    /// struct Name {
    ///     name: String,
    /// }
    ///
    /// let all = select((users.name,)).from(users).as_cte(names);
    /// let (sql, _) = with([all]).select_distinct(()).from(cte(names)).to_sql();
    /// assert!(sql.ends_with(r#") select distinct "names"."name" from "names""#));
    /// ```
    pub fn select_distinct<C: ColumnList>(self, columns: C) -> SelectBuilder<D, C> {
        SelectBuilder::new(self.database, columns)
            .distinct()
            .with_ctes(self.clause)
    }

    /// Starts an insert that can read the CTEs, as
    /// [`Session::insert`](crate::Session::insert). A written value reads one
    /// with [`sql!`](crate::sql!) and [`cte`].
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     position: i64,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(subquery, name = "user_count")]
    /// struct UserCount {
    ///     value: i64,
    /// }
    ///
    /// let counted = select((count(),)).from(users).as_cte(user_count);
    /// let last = PartialRow::new(users)
    ///     .set(users.position, sql!("(select value from {})", cte(user_count)));
    /// let (sql, _) = with([counted]).insert(users).values(&last).to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"with "user_count" as (select count(*) as "value" from "users") insert into "users" ("position") values ((select value from "user_count"))"#
    /// );
    /// ```
    pub fn insert<T: StoredTable>(self, table: T) -> InsertBuilder<T, D> {
        InsertBuilder::new(self.database, table).with_ctes(self.clause)
    }

    /// Starts an update that can read the CTEs, as
    /// [`Session::update`](crate::Session::update). An empty condition in a CTE
    /// is an error, see [`With`].
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "customers")]
    /// struct Customer {
    ///     id: i32,
    ///     order_count: i64,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "orders")]
    /// struct Order {
    ///     customer_id: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(subquery, name = "counts")]
    /// struct Count {
    ///     customer_id: i32,
    ///     orders: i64,
    /// }
    ///
    /// let counted = select((orders.customer_id, count()))
    ///     .from(orders)
    ///     .group_by(orders.customer_id)
    ///     .as_cte(counts);
    /// let (sql, _) = with([counted])
    ///     .update(customers)
    ///     .from(cte(counts))
    ///     .set(customers.order_count, counts.orders)
    ///     .where_(eq(counts.customer_id, customers.id))
    ///     .to_sql();
    /// assert!(sql.ends_with(
    ///     r#") update "customers" set "order_count" = "counts"."orders" from "counts" where "counts"."customer_id" = "customers"."id""#
    /// ));
    /// ```
    pub fn update<T: StoredTable>(self, table: T) -> UpdateBuilder<T, D> {
        UpdateBuilder::new(self.database, table).with_ctes(self.clause)
    }

    /// Starts a delete that can read the CTEs, as
    /// [`Session::delete`](crate::Session::delete). An empty condition in a CTE
    /// is an error, see [`With`].
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "orders")]
    /// struct Order {
    ///     id: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(subquery, name = "oldest")]
    /// struct Oldest {
    ///     id: i32,
    /// }
    ///
    /// let ten_oldest = select((orders.id,)).from(orders).order_by(orders.id).limit(10);
    /// let old_ids = select((oldest.id,)).from(cte(oldest));
    /// let (sql, _) = with([ten_oldest.as_cte(oldest)])
    ///     .delete(orders)
    ///     .where_(in_array(orders.id, old_ids))
    ///     .to_sql();
    /// assert!(sql.ends_with(
    ///     r#") delete from "orders" where "orders"."id" in (select "oldest"."id" from "oldest")"#
    /// ));
    /// ```
    pub fn delete<T: StoredTable>(self, table: T) -> Delete<T, D> {
        Delete::new(self.database, table).with_ctes(self.clause)
    }
}

/// Reads the CTE that `table` names, in `from`, in a join or as an argument of
/// [`sql!`](crate::sql!), where it renders as the name: `"order_counts"`.
///
/// The query, or a query around it, must get the CTE from
/// [`Session::with`](crate::Session::with). That is not checked: without it,
/// Postgres reports that the relation does not exist, or reads a table of that
/// name.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(subquery, name = "order_counts")]
/// struct OrderCount {
///     customer_id: i32,
///     orders: i64,
/// }
///
/// let (sql, _) = select((max(order_counts.orders),)).from(cte(order_counts)).to_sql();
/// assert_eq!(sql, r#"select max("order_counts"."orders") from "order_counts""#);
/// ```
pub fn cte<T: CteTable>(_table: T) -> CteName<T> {
    CteName(PhantomData)
}

/// A CTE read by its name. Created by [`cte`].
///
/// ```
/// use mizzle::CteName;
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(subquery, name = "order_counts")]
/// struct OrderCount {
///     orders: i64,
/// }
///
/// let counts: CteName<OrderCountTable> = cte(order_counts);
/// let query: Select<OrderCountTable> = select(()).from(counts);
/// ```
#[derive(Debug, Clone, Copy)]
#[must_use = "a CTE is read in the `from` or a join of a query, or in `sql!`"]
pub struct CteName<T>(PhantomData<fn() -> T>);

impl<T: CteTable> FromItem for CteName<T> {
    type Table = T;

    fn append_to(self, sql: &mut Sql) {
        sql.push_query_name::<T>();
    }
}

impl<T: CteTable, S> SqlArg<S, Nested> for CteName<T> {
    fn append_to(self, sql: &mut Sql) {
        sql.push_query_name::<T>();
    }
}
