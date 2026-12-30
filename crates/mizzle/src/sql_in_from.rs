//! A [`sql!`](crate::sql!) in `from` or in a join: a function that returns
//! rows, or a subquery that the builders cannot write. In Drizzle,
//! ``.from(sql`generate_series(1, 3) as number`)``.
//!
//! Drizzle's text names itself, and its columns have no types. Here a table
//! value names the rows and their columns, as for every other
//! [`Subquery`](crate::Subquery) (see `subquery_in_from.rs`).

use crate::type_rules::{DescribesRows, SqlQuery};
use crate::{Expr, Subquery};

impl Expr<(), SqlQuery> {
    /// Makes a [`sql!`](crate::sql!) something to read in
    /// [`from`](crate::SelectBuilder::from) or in a join, for SQL that the
    /// builders do not have: a function that returns rows, or a query in
    /// parentheses.
    ///
    /// `table` gives the rows a name and typed columns, as for
    /// [`Select::as_`](crate::Select::as_): the table value of a struct with
    /// `#[table(subquery)]`, or an [alias](crate::Alias) of a table for whole
    /// rows of it. The name is written after the text, so leave it out there.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "orders")]
    /// struct Order {
    ///     id: i32,
    ///     place: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(subquery, name = "place")]
    /// struct Place {
    ///     place: i32,
    /// }
    ///
    /// // The places from 1 to 10 without an order.
    /// let (sql, params) = select((place.place,))
    ///     .from(sql!("generate_series(1, {})", 10).as_table(place))
    ///     .left_join(orders, eq(orders.place, place.place))
    ///     .where_(is_null(orders.id))
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"select "place"."place" from generate_series(1, $1) "place" left join "orders" on "orders"."place" = "place"."place" where ("orders"."id" is null)"#
    /// );
    /// assert_eq!(params, [Value::I32(10)]);
    /// ```
    ///
    /// Postgres finds the columns by name:
    ///
    /// - The column of a function that returns single values, such as
    ///   `generate_series` or `unnest` of one array, has the name of the table.
    ///   So the struct above has the field `place` in the table `place`.
    /// - For other functions, name the columns in a query around the call:
    ///   `(select * from unnest({}, {}) as v (id, price))`.
    ///
    /// In a lateral join, such as
    /// [`left_join_lateral`](crate::Select::left_join_lateral), the text can
    /// use the columns of the tables before it:
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "products")]
    /// struct Product {
    ///     id: i32,
    ///     tags: Vec<String>,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(subquery, name = "tag")]
    /// struct Tag {
    ///     tag: String,
    /// }
    ///
    /// let (sql, _) = select((products.id, tag.tag))
    ///     .from(products)
    ///     .cross_join_lateral(sql!("unnest({})", products.tags).as_table(tag))
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"select "products"."id", "tag"."tag" from "products" cross join lateral unnest("products"."tags") "tag""#
    /// );
    /// ```
    ///
    /// The compiler does not read the text, so two things are left to you, as
    /// for [`as_cte`](Self::as_cte). Postgres or the decoding reports a mistake
    /// when the query runs:
    ///
    /// - The rows must have the columns of `table`, by name and with the same
    ///   types.
    /// - The text can use only the columns of tables that it can see. Columns of
    ///   any table compile.
    pub fn as_table<T: DescribesRows<Row>, Row>(self, _table: T) -> Subquery<T> {
        Subquery::new(self.into_sql().unwrap_or_default())
    }
}
