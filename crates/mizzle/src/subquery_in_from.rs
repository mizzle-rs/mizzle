//! [`Subquery`]: a select that stands in the `from` or a join of another
//! select or of an update, Drizzle's `query.as('name')`
//! (`drizzle-orm/src/subquery.ts`).
//!
//! Drizzle makes the columns of the subquery out of the keys of its list. Rust
//! needs their names and types when it compiles, so a struct describes them: a
//! `#[derive(Table)]` struct with `#[table(subquery)]`, whose table value has
//! the columns. To the rest of the crate the subquery is then a table like any
//! other. Only [`FromItem`] renders it as `(<query>) "name"`.
//!
//! The other places of a subquery have files of their own:
//!
//! - in a condition: `exists.rs`, and `conditions.rs` for `in_array` and the
//!   comparisons,
//! - as one value, such as a field of a column list: `subquery_value.rs`,
//! - in a lateral join, where it can use the tables before it:
//!   `lateral_join.rs`,
//! - in front of the query, which reads it by its name: `cte.rs`.
//!
//! For a query in FROM that is written in [`sql!`](crate::sql!), see
//! `sql_in_from.rs`, and for a subquery that uses columns of the query around
//! it, `correlated_subquery.rs`.

use core::marker::PhantomData;

use crate::type_rules::{DescribesRows, ListInScope, Nested, NoOuterTables, SqlArg};
use crate::{FromItem, FromSet, Select, Sql, Table};

/// A select whose rows the table `T` describes, for `from` and the joins of
/// [another select](crate::SelectBuilder::from) or of
/// [an update](crate::UpdateBuilder::from). Created by [`Select::as_`], and by
/// [`as_table`](crate::Expr::as_table) of a [`sql!`](crate::sql!).
///
/// `O` lists the outer tables that the select names with
/// [`correlated_with`](Select::correlated_with), as [`FromSet::Outer`] does.
/// A subquery that names any stands only in a lateral join, such as
/// [`Select::left_join_lateral`].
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
/// fn counted_orders() -> Subquery<OrderCountTable> {
///     select((orders.customer_id, count()))
///         .from(orders)
///         .group_by(orders.customer_id)
///         .as_(order_counts)
/// }
/// ```
#[derive(Debug, Clone)]
#[must_use = "a subquery does nothing until it is in the `from` or a join of a query"]
pub struct Subquery<T, O = ()> {
    /// What stands before the name: `(select ..)`, or the text of a `sql!`.
    query: Sql,
    types: PhantomData<fn() -> (T, O)>,
}

impl<T: Table, O: NoOuterTables> FromItem for Subquery<T, O> {
    type Table = T;

    fn append_to(self, sql: &mut Sql) {
        self.push_to(sql);
    }
}

impl<T: Table, O: NoOuterTables, S> SqlArg<S, Nested> for Subquery<T, O> {
    fn append_to(self, sql: &mut Sql) {
        self.push_to(sql);
    }
}

impl<T: Table, O> Subquery<T, O> {
    pub(crate) fn new(query: Sql) -> Self {
        Self {
            query,
            types: PhantomData,
        }
    }

    /// Appends `(<query>) "name"`.
    pub(crate) fn push_to(self, sql: &mut Sql) {
        sql.append(self.query);
        sql.push_text(" ");
        sql.push_query_name::<T>();
    }
}

impl<S: FromSet, D, C> Select<S, D, C> {
    /// Makes the query a subquery, for the [`from`](crate::SelectBuilder::from)
    /// or a join of another query. `table` names its columns: the table value
    /// of a struct with `#[table(subquery)]`, whose fields have the types of
    /// the listed columns, in list order.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "customers")]
    /// struct Customer {
    ///     id: i32,
    ///     name: String,
    /// }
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
    ///     .group_by(orders.customer_id);
    /// let query = select((customers.name, order_counts.orders))
    ///     .from(customers)
    ///     .left_join(
    ///         counts.as_(order_counts),
    ///         eq(order_counts.customer_id, customers.id),
    ///     );
    /// assert_eq!(
    ///     query.to_sql().0,
    ///     r#"select "customers"."name", "order_counts"."orders" from "customers" left join (select "orders"."customer_id", count(*) as "orders" from "orders" group by "orders"."customer_id") "order_counts" on "order_counts"."customer_id" = "customers"."id""#
    /// );
    /// ```
    ///
    /// Postgres finds the columns by name. An expression without a name gets
    /// the one of its field, as `count()` above. A column keeps its own, so
    /// name it with [`as_`](crate::Column::as_) when the field is called
    /// something else, `orders.id.as_("order_id")`. Otherwise Postgres rejects
    /// the query, because the column does not exist.
    ///
    /// Whole rows of a table need no struct of their own. Name them with an
    /// [alias](crate::Alias) of the table:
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
    /// struct Newest;
    ///
    /// impl Alias for Newest {
    ///     const NAME: &'static str = "newest";
    /// }
    ///
    /// let newest = orders.alias::<Newest>();
    /// let ten_newest = select(()).from(orders).order_by(desc(orders.id)).limit(10);
    /// let (sql, _) = select(()).from(ten_newest.as_(newest)).order_by(newest.id).to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"select "newest"."id" from (select "orders"."id" from "orders" order by "orders"."id" desc limit $1) "newest" order by "newest"."id""#
    /// );
    /// ```
    ///
    /// The subquery can start from [`select`](crate::select) or from a
    /// database: only the outer query runs. To use the same struct twice in
    /// one query, give one of the two an alias, as with tables.
    ///
    /// A subquery that names a table with
    /// [`correlated_with`](Self::correlated_with) goes into a lateral join, such
    /// as [`left_join_lateral`](Select::left_join_lateral).
    pub fn as_<T, I>(self, _table: T) -> Subquery<T, S::Outer>
    where
        C: ListInScope<S, I>,
        T: DescribesRows<C::Row>,
    {
        let mut clauses = self.into_clauses();
        clauses.name_unnamed_fields(T::COLUMNS);
        let mut query = Sql::default();
        query.push_subquery(clauses);
        Subquery::new(query)
    }
}
