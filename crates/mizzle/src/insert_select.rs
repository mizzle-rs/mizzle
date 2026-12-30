//! `insert ... select`: [`InsertBuilder::select`] inserts the rows of a query.
//! Drizzle's `insert(table, 'name').select(query)`
//! (`drizzle-orm/src/pg-core/query-builders/insert.ts:189`). The columns that
//! they fill are listed in `insert_columns.rs`.
//!
//! Drizzle matches the query's keys with the columns of the table. A list in
//! Rust has no keys, so the two lists match by position, as in SQL. The rule
//! [`FillsColumns`] compares their types.

use crate::type_rules::{FillsColumns, ListInScope, Nested, NoOuterTables, SqlQuery};
use crate::write_clauses::InsertSource;
use crate::{Expr, FromSet, Insert, InsertBuilder, Select, Table};

impl<T: Table, D, C, O> InsertBuilder<T, D, C, O> {
    /// Inserts the rows that `query` returns, in one statement.
    ///
    /// After [`columns`](Self::columns), the query lists one value for each of
    /// these columns, in the same order and of the same type. A value that is
    /// never `NULL` also fills an `Option` column. Without `columns`, the query
    /// returns whole rows of the table. Postgres rejects their values for
    /// generated columns, so list the other columns of such a table.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     role: String,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "notifications")]
    /// struct Notification {
    ///     user_id: i32,
    ///     message: String,
    /// }
    ///
    /// let admins = select((users.id, sql!(String, "{}", "New order")))
    ///     .from(users)
    ///     .where_(eq(users.role, "admin"));
    /// let (sql, _) = insert(notifications)
    ///     .columns((notifications.user_id, notifications.message))
    ///     .select(admins)
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"insert into "notifications" ("user_id", "message") select "id", $1 from "users" where "users"."role" = $2"#
    /// );
    /// ```
    ///
    /// An empty condition in the query, such as [`and`](crate::and) of no
    /// filters, is an error when the insert is awaited
    /// ([`QueryError::EmptyCondition`](crate::QueryError::EmptyCondition)), as
    /// for an update: the insert would write more rows than you may expect. To
    /// insert every row, leave out `where_`.
    ///
    /// The query can start from [`select`](crate::select()) or from a database:
    /// only the insert runs. To move rows, delete them in a
    /// [CTE](crate::DeleteReturning::as_cte) in front of the insert, and read
    /// the CTE in the query:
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
    /// #[table(name = "archived_orders")]
    /// struct ArchivedOrder {
    ///     order_id: i32,
    /// }
    ///
    /// struct Deleted;
    ///
    /// impl Alias for Deleted {
    ///     const NAME: &'static str = "deleted";
    /// }
    ///
    /// async fn archive<D: Session>(db: &D, id: i32) -> Result<u64, D::Error> {
    ///     let deleted = orders.cte_alias::<Deleted>();
    ///     let delete_order = delete(orders).where_(eq(orders.id, id)).returning();
    ///     db.with([delete_order.as_cte(deleted)])
    ///         .insert(archived_orders)
    ///         .columns((archived_orders.order_id,))
    ///         .select(select((deleted.id,)).from(cte(deleted)))
    ///         .await
    /// }
    /// ```
    ///
    /// A query written in [`sql!`](crate::sql!) works too. The compiler does not
    /// read its text, so nothing compares its columns with those of the insert
    /// before it runs.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "days")]
    /// struct Day {
    ///     number: i32,
    /// }
    ///
    /// let (sql, _) = insert(days).select(sql!("select generate_series(1, {})", 7)).to_sql();
    /// assert_eq!(sql, r#"insert into "days" ("number") select generate_series(1, $1)"#);
    /// ```
    pub fn select<Q: InsertQuery<T, C, I>, I>(self, query: Q) -> Insert<T, D> {
        query.insert_with(self)
    }
}

/// A query whose rows an insert into table `T` can write, as
/// [`InsertBuilder::select`] takes it: a [`Select`], or a whole query in
/// [`sql!`](crate::sql!). `C` is the `C` of the [`InsertBuilder`], and `I` the
/// marker of the query's [column list](crate::type_rules::ListInScope). User
/// code does not need to name it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a query whose rows can be inserted into `{T}`",
    label = "expected a select, or a query in `sql!`"
)]
pub trait InsertQuery<T, C, I> {
    /// Gives the insert this query, which returns its rows.
    fn insert_with<D, O>(self, builder: InsertBuilder<T, D, C, O>) -> Insert<T, D>;
}

impl<T, C, S, Q, L, I> InsertQuery<T, C, I> for Select<S, Q, L>
where
    T: Table,
    S: FromSet,
    S::Outer: NoOuterTables,
    L: ListInScope<S, I, Row: FillsColumns<T, C>>,
{
    fn insert_with<D, O>(self, builder: InsertBuilder<T, D, C, O>) -> Insert<T, D> {
        builder.with_source(InsertSource::Select(Box::new(self.into_clauses())))
    }
}

impl<T: Table, C> InsertQuery<T, C, Nested> for Expr<(), SqlQuery> {
    fn insert_with<D, O>(self, builder: InsertBuilder<T, D, C, O>) -> Insert<T, D> {
        builder.with_sql_query(self.into_sql().unwrap_or_default())
    }
}
