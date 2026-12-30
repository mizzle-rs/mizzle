//! The aggregate functions [`count`], [`count_non_null`], [`count_distinct`],
//! [`sum`], [`sum_distinct`], [`avg`], [`avg_distinct`], [`min`] and
//! [`max`], ported from Drizzle's `sql/functions/aggregate.ts`.
//!
//! Each returns an [`Expr`] for a [column list](crate::ColumnList),
//! [`having`](crate::Select::having) and
//! [`order_by`](crate::Select::order_by), typed as Postgres returns it.
//! Drizzle reads sums and averages as strings. All but the counts are an
//! `Option`: Postgres returns `NULL` when there is no value to aggregate.

use crate::type_rules::{ColumnOrExpr, Summable, sql_or_null};
use crate::{Expr, FromValue, Sql};

/// `count(*)`: the number of rows, or of the rows in each group.
///
/// For the row count of one table, [`Session::count`](crate::Session::count)
/// is shorter.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     city: String,
/// }
///
/// let query = select((users.city, count()))
///     .from(users)
///     .group_by(users.city)
///     .having(gt(count(), 10))
///     .order_by(desc(count()));
/// let (sql, params) = query.to_sql();
/// assert_eq!(
///     sql,
///     r#"select "city", count(*) from "users" group by "users"."city" having count(*) > $1 order by count(*) desc"#
/// );
/// assert_eq!(params, [Value::I64(10)]);
/// ```
pub fn count<S>() -> Expr<i64, S> {
    let mut sql = Sql::default();
    sql.push_text("count(*)");
    Expr::new(sql)
}

/// `count(operand)`: the number of rows where the operand is not `NULL`.
/// Drizzle's `count(column)`.
///
/// After a left join, counting a column of the joined table gives 0 for a
/// row that matched nothing, where [`count`] gives 1.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     email: Option<String>,
/// }
///
/// let (sql, _) = select((count_non_null(users.email),)).from(users).to_sql();
/// assert_eq!(sql, r#"select count("email") from "users""#);
/// ```
pub fn count_non_null<V, S, I>(operand: impl ColumnOrExpr<V, S, I>) -> Expr<i64, S> {
    aggregate("count(", operand)
}

/// `count(distinct operand)`: the number of different values, without
/// `NULL`.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     city: String,
/// }
///
/// let (sql, _) = select((count_distinct(users.city),)).from(users).to_sql();
/// assert_eq!(sql, r#"select count(distinct "city") from "users""#);
/// ```
pub fn count_distinct<V, S, I>(operand: impl ColumnOrExpr<V, S, I>) -> Expr<i64, S> {
    aggregate("count(distinct ", operand)
}

/// `sum(operand)`: the sum of the values that are not `NULL`, or `None`
/// without any.
///
/// It reads as the type Postgres returns, which is wider than the column's:
/// an `i64` for an `i32` column, a [`Numeric`](crate::Numeric) for an `i64`
/// column. [`Summable`] lists them all.
///
/// To get 0 instead of `None`, and an `i64` for a sum that surely fits one,
/// wrap it in SQL:
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::Numeric;
///
/// #[derive(Table)]
/// #[table(name = "orders")]
/// struct Order {
///     total_cents: i64,
/// }
///
/// let total: Expr<Option<Numeric>, OrderTable> = sum(orders.total_cents);
/// let or_zero = sql!(i64, "coalesce({}, 0)::bigint", sum(orders.total_cents));
/// let query = select((total, or_zero)).from(orders);
/// assert_eq!(
///     query.to_sql().0,
///     r#"select sum("total_cents"), coalesce(sum("total_cents"), 0)::bigint from "orders""#
/// );
/// ```
pub fn sum<V: Summable, S, I>(operand: impl ColumnOrExpr<V, S, I>) -> Expr<Option<V::Sum>, S> {
    aggregate("sum(", operand)
}

/// `sum(distinct operand)`: [`sum`], with each different value added once.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "orders")]
/// struct Order {
///     total_cents: i64,
/// }
///
/// let (sql, _) = select((sum_distinct(orders.total_cents),)).from(orders).to_sql();
/// assert_eq!(sql, r#"select sum(distinct "total_cents") from "orders""#);
/// ```
pub fn sum_distinct<V: Summable, S, I>(
    operand: impl ColumnOrExpr<V, S, I>,
) -> Expr<Option<V::Sum>, S> {
    aggregate("sum(distinct ", operand)
}

/// `avg(operand)`: the average of the values that are not `NULL`, or `None`
/// without any.
///
/// The average of integers is a [`Numeric`](crate::Numeric), of `f32` and
/// `f64` an `f64` ([`Summable`] lists the types).
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::Numeric;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     age: i32,
/// }
///
/// let average: Expr<Option<Numeric>, UserTable> = avg(users.age);
/// let query = select((average,)).from(users);
/// assert_eq!(query.to_sql().0, r#"select avg("age") from "users""#);
/// ```
pub fn avg<V: Summable, S, I>(operand: impl ColumnOrExpr<V, S, I>) -> Expr<Option<V::Average>, S> {
    aggregate("avg(", operand)
}

/// `avg(distinct operand)`: [`avg`], with each different value counted once.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     age: i32,
/// }
///
/// let (sql, _) = select((avg_distinct(users.age),)).from(users).to_sql();
/// assert_eq!(sql, r#"select avg(distinct "age") from "users""#);
/// ```
pub fn avg_distinct<V: Summable, S, I>(
    operand: impl ColumnOrExpr<V, S, I>,
) -> Expr<Option<V::Average>, S> {
    aggregate("avg(distinct ", operand)
}

/// `min(operand)`: the smallest value that is not `NULL`, or `None` without
/// any. It has the operand's type.
///
/// Postgres has no `min` and `max` for some types, such as `boolean` and
/// `jsonb`, and rejects the query when it runs.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     name: String,
///     age: Option<i32>,
/// }
///
/// let first_name: Expr<Option<String>, UserTable> = min(users.name);
/// let lowest_age: Expr<Option<i32>, UserTable> = min(users.age);
/// let query = select((first_name, lowest_age)).from(users);
/// assert_eq!(query.to_sql().0, r#"select min("name"), min("age") from "users""#);
/// ```
pub fn min<V: FromValue, S, I>(operand: impl ColumnOrExpr<V, S, I>) -> Expr<V::Nullable, S> {
    aggregate("min(", operand)
}

/// `max(operand)`: the largest value that is not `NULL`, or `None` without
/// any. Everything else is as in [`min`].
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
/// let longest_name: Expr<Option<i32>, UserTable> = max(sql!(i32, "length({})", users.name));
/// let query = select((longest_name,)).from(users);
/// assert_eq!(query.to_sql().0, r#"select max(length("name")) from "users""#);
/// ```
pub fn max<V: FromValue, S, I>(operand: impl ColumnOrExpr<V, S, I>) -> Expr<V::Nullable, S> {
    aggregate("max(", operand)
}

/// `<opening>operand)`, where `opening` is a function name and its opening
/// parenthesis. The caller names the type `R` that Postgres returns.
fn aggregate<V, R, S, I>(opening: &'static str, operand: impl ColumnOrExpr<V, S, I>) -> Expr<R, S> {
    let mut sql = Sql::default();
    sql.push_text(opening);
    sql.append(sql_or_null(operand));
    sql.push_text(")");
    Expr::new(sql)
}
