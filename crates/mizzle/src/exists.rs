//! [`exists`] and [`not_exists`], the conditions that ask whether a subquery
//! returns a row (`drizzle-orm/src/sql/expressions/conditions.ts:423`).
//!
//! [`in_array`](crate::in_array) and the comparisons in `conditions.rs` take a
//! subquery too. For one that uses columns of the query around it, see
//! `correlated_subquery.rs`.

use crate::type_rules::{ListInScope, OuterTables};
use crate::{Condition, FromSet, Select, Sql};

/// `exists (subquery)`: the subquery returns at least one row.
///
/// The subquery usually uses a column of the outer query, whose table it names
/// with [`correlated_with`](Select::correlated_with). It can start from
/// [`select`](crate::select) or from a database (`db.select(..)`): only the
/// outer query runs.
///
/// An update or a delete with a subquery whose `where_` or `having` got an
/// empty condition, such as [`and`](crate::and) of no filters, is an error
/// when awaited
/// ([`QueryError::EmptyCondition`](crate::QueryError::EmptyCondition)). A
/// select runs the subquery without the condition.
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
/// #[table(name = "orders")]
/// struct Order {
///     id: i64,
///     user_id: i32,
/// }
///
/// let orders_of_user = select(())
///     .from(orders)
///     .correlated_with(users)
///     .where_(eq(orders.user_id, users.id));
/// let (sql, _) = select(()).from(users).where_(exists(orders_of_user)).to_sql();
/// assert_eq!(
///     sql,
///     r#"select "id" from "users" where exists (select "orders"."id", "orders"."user_id" from "orders" where "orders"."user_id" = "users"."id")"#
/// );
/// ```
pub fn exists<S, Q, D, C, I, J>(subquery: Select<Q, D, C>) -> Condition<S>
where
    Q: FromSet,
    Q::Outer: OuterTables<S, I>,
    C: ListInScope<Q, J>,
{
    Condition::new(existence_test("exists ", subquery.into_subquery()))
}

/// `not exists (subquery)`: the subquery returns no row.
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
/// #[table(name = "orders")]
/// struct Order {
///     user_id: i32,
/// }
///
/// let orders_of_user = select(())
///     .from(orders)
///     .correlated_with(users)
///     .where_(eq(orders.user_id, users.id));
/// let (sql, _) = delete(users).where_(not_exists(orders_of_user)).to_sql();
/// assert_eq!(
///     sql,
///     r#"delete from "users" where not exists (select "orders"."user_id" from "orders" where "orders"."user_id" = "users"."id")"#
/// );
/// ```
pub fn not_exists<S, Q, D, C, I, J>(subquery: Select<Q, D, C>) -> Condition<S>
where
    Q: FromSet,
    Q::Outer: OuterTables<S, I>,
    C: ListInScope<Q, J>,
{
    Condition::operation(existence_test("not exists ", subquery.into_subquery()))
}

fn existence_test(operator: &'static str, subquery: Sql) -> Sql {
    let mut sql = Sql::default();
    sql.push_text(operator);
    sql.append(subquery);
    sql
}
