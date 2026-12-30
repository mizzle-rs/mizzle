//! [`Select::as_value`]: a subquery that stands for one value, in a column
//! list, a sort key, a [`sql!`](crate::sql!) or the value that an update
//! writes.
//!
//! On the right side of a comparison, `eq(orders.cents, subquery)`, a query
//! needs no call: it is an [`Operand`](crate::type_rules::Operand) itself, as
//! it is a list for [`in_array`](crate::in_array).

use crate::type_rules::{ListInScope, OneColumn, OuterTables};
use crate::{Expr, FromSet, Select};

impl<S: FromSet, D, C> Select<S, D, C> {
    /// Makes the query one value of another query, Drizzle's subquery in
    /// `db.select({ .. })`. The query lists exactly one column or expression.
    ///
    /// The value is an `Option`, also for a column that is never `NULL`: a
    /// subquery that finds no row gives `NULL`. One that finds several rows is
    /// an error of Postgres.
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
    ///     id: i32,
    ///     customer_id: i32,
    /// }
    ///
    /// let newest_order = select((max(orders.id),))
    ///     .from(orders)
    ///     .correlated_with(customers)
    ///     .where_(eq(orders.customer_id, customers.id));
    /// let newest_id: Expr<Option<i32>, CustomerTable> = newest_order.as_value();
    /// let query = select((customers.name, newest_id))
    ///     .from(customers);
    /// assert_eq!(
    ///     query.to_sql().0,
    ///     r#"select "name", (select max("orders"."id") from "orders" where "orders"."customer_id" = "customers"."id") from "customers""#
    /// );
    /// ```
    ///
    /// The result is an [`Expr`], so [`as_`](Expr::as_) names it, to sort by
    /// it. To replace the `NULL`, put it in a [`sql!`](crate::sql!):
    /// `sql!(i32, "coalesce({}, 0)", query.as_value())`.
    ///
    /// The right side of a comparison takes the query without this call,
    /// `eq(orders.id, query)`. For the number of rows of a table, see
    /// [`TableCount::as_value`](crate::TableCount::as_value), which is never
    /// `NULL`.
    ///
    /// An insert or an update that writes the value is refused when the subquery
    /// got an empty condition
    /// ([`QueryError::EmptyCondition`](crate::QueryError::EmptyCondition)),
    /// as with a subquery in its `where_`.
    // `V` is a parameter, because with `OneColumn::Value` as the return type
    // rustc hides the message of `OneColumn` behind "method cannot be called".
    pub fn as_value<V, O, I, J>(self) -> Expr<V, O>
    where
        C: ListInScope<S, J, Rows: OneColumn<Value = V>>,
        S::Outer: OuterTables<O, I>,
    {
        Expr::new(self.into_subquery())
    }
}
