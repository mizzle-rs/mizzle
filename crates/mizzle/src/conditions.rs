//! Conditions for `where_`: the comparisons [`eq`], [`ne`], [`gt`], [`gte`],
//! [`lt`], [`lte`], the list tests [`in_array`], [`not_in_array`], the null
//! tests [`is_null`], [`is_not_null`], the pattern matches [`like`],
//! [`not_like`], [`ilike`], [`not_ilike`], the range tests [`between`],
//! [`not_between`], and [`and`], [`or`], [`not`] to combine them, ported
//! from Drizzle's `sql/expressions/conditions.ts`.
//!
//! The left side is a column or an expression ([`ColumnOrExpr`]), so
//! `gt(count(), 1)` works in [`having`](crate::Select::having).
//!
//! A condition can be an operand of another one, and Postgres must read the two in
//! the order of the Rust calls. So one that is an operator without parentheses
//! around it is built with `Condition::operation`, which adds them where the
//! condition is an operand. Drizzle leaves them out (decision #177).

use crate::type_rules::{ColumnOrExpr, InArrayList, Operand, RightSide, Text, sql_or_null};
use crate::{Expr, Sql};

/// A boolean SQL expression for `where_`, in a query whose FROM set is `S`.
///
/// Built by the condition functions, or by [`sql!`](crate::sql!) for SQL
/// they do not cover. `S` is inferred from the query the condition is
/// passed to.
///
/// A condition can be empty: [`and`] or [`or`] of no conditions, or one that
/// [`if_`](Expr::if_) leaves out. An empty condition renders as nothing, so a
/// select's `where_` with it adds no `where` clause, as Drizzle's `undefined`
/// condition does. An update or a delete with an empty condition, or an upsert
/// with an empty [`DoUpdate::set_where`](crate::DoUpdate::set_where), is an
/// error when awaited
/// ([`QueryError::EmptyCondition`](crate::QueryError::EmptyCondition)).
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
/// let condition: Condition<UserTable> = and([eq(users.name, "John"), gt(users.id, 10)]);
/// let (sql, params) = select(()).from(users).where_(condition).to_sql();
/// assert_eq!(
///     sql,
///     r#"select "id", "name" from "users" where (("users"."name" = $1) and ("users"."id" > $2))"#
/// );
/// assert_eq!(params, [Value::Text("John".to_owned()), Value::I32(10)]);
///
/// let (sql, _) = select(()).from(users).where_(and([])).to_sql();
/// assert_eq!(sql, r#"select "id", "name" from "users""#);
/// ```
pub type Condition<S> = Expr<bool, S>;

impl<S> Expr<bool, S> {
    /// Keeps the condition when `applies` is true, and makes it empty
    /// otherwise, Drizzle's `.if(..)`. Use it for an optional filter: [`and`]
    /// and [`or`] drop an empty condition.
    ///
    /// On its own, an empty condition adds nothing to a select, and it is an
    /// error in an update or a delete
    /// ([`QueryError::EmptyCondition`](crate::QueryError::EmptyCondition)).
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     age: i32,
    /// }
    ///
    /// let only_adults = false;
    /// let filter = and([gt(users.id, 10), gte(users.age, 18).if_(only_adults)]);
    /// let (sql, _) = select(()).from(users).where_(filter).to_sql();
    /// assert_eq!(sql, r#"select "id", "age" from "users" where "users"."id" > $1"#);
    /// ```
    ///
    /// The condition is built in both cases. When its value exists only
    /// sometimes, push the condition to a `Vec` in an `if let`, and pass that to
    /// [`and`].
    pub fn if_(self, applies: bool) -> Self {
        if applies { self } else { and([]) }
    }
}

/// `left = right`, where `left` is a column or an expression, and `right`
/// one of these or a value.
///
/// Comparing with `NULL` this way is never true in SQL, as in Drizzle. Use
/// [`is_null`].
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
/// let (sql, params) = select(()).from(users).where_(eq(users.name, "John")).to_sql();
/// assert_eq!(sql, r#"select "id", "name" from "users" where "users"."name" = $1"#);
/// assert_eq!(params, [Value::Text("John".to_owned())]);
/// ```
///
/// A `&str` compares with a `String` column only. An `Option<String>` column
/// takes an `Option<String>`, and a borrowed list needs `&str`s:
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     name: String,
///     nick: Option<String>,
/// }
///
/// let names = vec!["John".to_owned(), "Jane".to_owned()];
///
/// let filter = and([
///     eq(users.nick, Some("Jo".into())),
///     in_array(users.name, names.iter().map(String::as_str)),
/// ]);
/// let (_, params) = select(()).from(users).where_(filter).to_sql();
/// assert_eq!(params.len(), 3);
/// ```
///
/// `right` can also be a subquery that lists one column, here and in the other
/// comparisons. It must find at most one row, and finding none compares with
/// `NULL`. On the left side, call [`as_value`](crate::Select::as_value) on it.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "orders")]
/// struct Order {
///     id: i32,
///     cents: i64,
/// }
///
/// let highest = select((max(orders.cents),)).from(orders);
/// let (sql, _) = select(()).from(orders).where_(eq(orders.cents, highest)).to_sql();
/// assert!(sql.ends_with(r#" where "orders"."cents" = (select max("orders"."cents") from "orders")"#));
/// ```
pub fn eq<V, S, I, J>(
    left: impl ColumnOrExpr<V, S, I>,
    right: impl Operand<V, S, J>,
) -> Condition<S> {
    compare(left, " = ", right)
}

/// `left <> right`, where `left` is a column or an expression, and `right`
/// one of these or a value.
///
/// Like [`eq`], it is never true when either side is `NULL`.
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
/// let (sql, params) = select(()).from(users).where_(ne(users.name, "John")).to_sql();
/// assert_eq!(sql, r#"select "id", "name" from "users" where "users"."name" <> $1"#);
/// assert_eq!(params, [Value::Text("John".to_owned())]);
/// ```
pub fn ne<V, S, I, J>(
    left: impl ColumnOrExpr<V, S, I>,
    right: impl Operand<V, S, J>,
) -> Condition<S> {
    compare(left, " <> ", right)
}

/// `left > right`, where `left` is a column or an expression, and `right`
/// one of these or a value.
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
/// let (sql, params) = select(()).from(orders).where_(gt(orders.total_cents, 1000)).to_sql();
/// assert_eq!(
///     sql,
///     r#"select "total_cents" from "orders" where "orders"."total_cents" > $1"#
/// );
/// assert_eq!(params, [Value::I64(1000)]);
/// ```
pub fn gt<V, S, I, J>(
    left: impl ColumnOrExpr<V, S, I>,
    right: impl Operand<V, S, J>,
) -> Condition<S> {
    compare(left, " > ", right)
}

/// `left >= right`, where `left` is a column or an expression, and `right`
/// one of these or a value.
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
/// let (sql, params) = select(()).from(users).where_(gte(users.age, 18)).to_sql();
/// assert_eq!(sql, r#"select "age" from "users" where "users"."age" >= $1"#);
/// assert_eq!(params, [Value::I32(18)]);
/// ```
pub fn gte<V, S, I, J>(
    left: impl ColumnOrExpr<V, S, I>,
    right: impl Operand<V, S, J>,
) -> Condition<S> {
    compare(left, " >= ", right)
}

/// `left < right`, where `left` is a column or an expression, and `right`
/// one of these or a value.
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
/// let (sql, params) = select(()).from(users).where_(lt(users.age, 18)).to_sql();
/// assert_eq!(sql, r#"select "age" from "users" where "users"."age" < $1"#);
/// assert_eq!(params, [Value::I32(18)]);
/// ```
pub fn lt<V, S, I, J>(
    left: impl ColumnOrExpr<V, S, I>,
    right: impl Operand<V, S, J>,
) -> Condition<S> {
    compare(left, " < ", right)
}

/// `left <= right`, where `left` is a column or an expression, and `right`
/// one of these or a value.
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
/// let (sql, params) = select(()).from(users).where_(lte(users.age, 18)).to_sql();
/// assert_eq!(sql, r#"select "age" from "users" where "users"."age" <= $1"#);
/// assert_eq!(params, [Value::I32(18)]);
/// ```
pub fn lte<V, S, I, J>(
    left: impl ColumnOrExpr<V, S, I>,
    right: impl Operand<V, S, J>,
) -> Condition<S> {
    compare(left, " <= ", right)
}

/// `column in (a, b, ..)`: the column equals one of the values.
///
/// Takes an array, a `Vec` or any iterator of values (or of columns), each
/// sent as its own parameter. With no values it renders `1 = 0`, which no
/// row matches, as in Drizzle.
///
/// It also takes a subquery that lists one column, which can be
/// [correlated](crate::Select::correlated_with), and in a prepared query a
/// [placeholder](crate::Placeholder) of a `Vec`. That is one array parameter,
/// `column = any($1)`, so the query fits a list of any length.
///
/// Postgres takes at most 65535 parameters in one query. A query with more is
/// refused ([`QueryError::TooManyParameters`](crate::QueryError::TooManyParameters)).
/// Send a longer list as one array, with `any` in a [`sql!`](crate::sql!), as in
/// the last lines of the example.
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
/// let (sql, params) = select(()).from(users).where_(in_array(users.id, [1, 2])).to_sql();
/// assert_eq!(sql, r#"select "id" from "users" where "users"."id" in ($1, $2)"#);
/// assert_eq!(params, [Value::I32(1), Value::I32(2)]);
///
/// let (sql, _) = select(()).from(users).where_(in_array(users.id, Vec::<i32>::new())).to_sql();
/// assert_eq!(sql, r#"select "id" from "users" where 1 = 0"#);
///
/// #[derive(Table)]
/// #[table(name = "orders")]
/// struct Order {
///     user_id: i32,
/// }
///
/// let buyers = select((orders.user_id,)).from(orders);
/// let (sql, _) = select(()).from(users).where_(in_array(users.id, buyers)).to_sql();
/// assert_eq!(
///     sql,
///     r#"select "id" from "users" where "users"."id" in (select "orders"."user_id" from "orders")"#
/// );
///
/// let many_ids: Vec<i32> = (1..=100_000).collect();
/// let is_listed = sql!("{} = any({})", users.id, many_ids);
/// let (sql, params) = select(()).from(users).where_(is_listed).to_sql();
/// assert_eq!(sql, r#"select "id" from "users" where "users"."id" = any($1)"#);
/// assert_eq!(params.len(), 1);
/// ```
pub fn in_array<V, S, I, J>(
    left: impl ColumnOrExpr<V, S, I>,
    values: impl RightSide<Kind: InArrayList<V, S, J>>,
) -> Condition<S> {
    list_test(left, values.into_kind(), false)
}

/// `column not in (a, b, ..)`: the column equals none of the values.
///
/// With no values it renders `1 = 1`, which every row matches, as in
/// Drizzle. Like [`ne`], it is never true when the column is `NULL`.
///
/// It also takes a subquery that lists one column. When one of its rows is
/// `NULL`, the condition is never true, so no row matches. For a nullable
/// column, filter with [`is_not_null`] in the subquery, or use
/// [`not_exists`](crate::not_exists).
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
/// let (sql, _) = select(())
///     .from(users)
///     .where_(not_in_array(users.name, ["John", "Jane"]))
///     .to_sql();
/// assert_eq!(sql, r#"select "name" from "users" where "users"."name" not in ($1, $2)"#);
///
/// let (sql, _) = select(())
///     .from(users)
///     .where_(not_in_array(users.name, Vec::<String>::new()))
///     .to_sql();
/// assert_eq!(sql, r#"select "name" from "users" where 1 = 1"#);
/// ```
pub fn not_in_array<V, S, I, J>(
    left: impl ColumnOrExpr<V, S, I>,
    values: impl RightSide<Kind: InArrayList<V, S, J>>,
) -> Condition<S> {
    list_test(left, values.into_kind(), true)
}

/// `(column is null)`: the column holds `NULL`.
///
/// It takes any column, not only `Option` ones: after a left join, a column
/// declared `not null` reads as `NULL` where nothing matched.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     deleted_at: Option<i64>,
/// }
///
/// let (sql, _) = select(()).from(users).where_(is_null(users.deleted_at)).to_sql();
/// assert_eq!(
///     sql,
///     r#"select "id", "deleted_at" from "users" where ("users"."deleted_at" is null)"#
/// );
/// ```
pub fn is_null<V, S, I>(operand: impl ColumnOrExpr<V, S, I>) -> Condition<S> {
    null_test(operand, " is null)")
}

/// `(column is not null)`: the column holds a value.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     deleted_at: Option<i64>,
/// }
///
/// let (sql, _) = select(()).from(users).where_(is_not_null(users.deleted_at)).to_sql();
/// assert_eq!(
///     sql,
///     r#"select "id", "deleted_at" from "users" where ("users"."deleted_at" is not null)"#
/// );
/// ```
pub fn is_not_null<V, S, I>(operand: impl ColumnOrExpr<V, S, I>) -> Condition<S> {
    null_test(operand, " is not null)")
}

/// `column like pattern`: the text matches the pattern, case-sensitively.
///
/// In the pattern, `%` matches any run of characters and `_` one character.
/// The column must hold text ([`Text`]), the pattern is a string or another
/// text column. A `NULL` column matches no pattern.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "cars")]
/// struct Car {
///     name: String,
/// }
///
/// let (sql, params) = select(()).from(cars).where_(like(cars.name, "%Turbo%")).to_sql();
/// assert_eq!(sql, r#"select "name" from "cars" where "cars"."name" like $1"#);
/// assert_eq!(params, [Value::Text("%Turbo%".to_owned())]);
/// ```
pub fn like<V: Text, S, I, J>(
    left: impl ColumnOrExpr<V, S, I>,
    pattern: impl Operand<String, S, J>,
) -> Condition<S> {
    compare(left, " like ", pattern)
}

/// `column not like pattern`: the text does not match the pattern.
///
/// Like [`like`], it is never true when the column is `NULL`.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "cars")]
/// struct Car {
///     name: String,
/// }
///
/// let (sql, _) = select(()).from(cars).where_(not_like(cars.name, "%Rover%")).to_sql();
/// assert_eq!(sql, r#"select "name" from "cars" where "cars"."name" not like $1"#);
/// ```
pub fn not_like<V: Text, S, I, J>(
    left: impl ColumnOrExpr<V, S, I>,
    pattern: impl Operand<String, S, J>,
) -> Condition<S> {
    compare(left, " not like ", pattern)
}

/// `column ilike pattern`: [`like`], ignoring case.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "cars")]
/// struct Car {
///     name: String,
/// }
///
/// let (sql, _) = select(()).from(cars).where_(ilike(cars.name, "%turbo%")).to_sql();
/// assert_eq!(sql, r#"select "name" from "cars" where "cars"."name" ilike $1"#);
/// ```
pub fn ilike<V: Text, S, I, J>(
    left: impl ColumnOrExpr<V, S, I>,
    pattern: impl Operand<String, S, J>,
) -> Condition<S> {
    compare(left, " ilike ", pattern)
}

/// `column not ilike pattern`: [`not_like`], ignoring case.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "cars")]
/// struct Car {
///     name: String,
/// }
///
/// let (sql, _) = select(()).from(cars).where_(not_ilike(cars.name, "%rover%")).to_sql();
/// assert_eq!(sql, r#"select "name" from "cars" where "cars"."name" not ilike $1"#);
/// ```
pub fn not_ilike<V: Text, S, I, J>(
    left: impl ColumnOrExpr<V, S, I>,
    pattern: impl Operand<String, S, J>,
) -> Condition<S> {
    compare(left, " not ilike ", pattern)
}

/// `column between min and max`: `min <= column <= max`, both ends included.
///
/// Each bound is a value or another column, under the rules of [`eq`].
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "cars")]
/// struct Car {
///     year: i32,
/// }
///
/// let (sql, params) = select(()).from(cars).where_(between(cars.year, 1990, 1999)).to_sql();
/// assert_eq!(sql, r#"select "year" from "cars" where "cars"."year" between $1 and $2"#);
/// assert_eq!(params, [Value::I32(1990), Value::I32(1999)]);
/// ```
pub fn between<V, S, I, J, K>(
    left: impl ColumnOrExpr<V, S, I>,
    min: impl Operand<V, S, J>,
    max: impl Operand<V, S, K>,
) -> Condition<S> {
    range_test(left, " between ", min, max)
}

/// `column not between min and max`: the column is below `min` or above
/// `max`.
///
/// Like [`between`], it is never true when the column is `NULL`.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "cars")]
/// struct Car {
///     year: i32,
/// }
///
/// let (sql, _) = select(()).from(cars).where_(not_between(cars.year, 1970, 1979)).to_sql();
/// assert_eq!(sql, r#"select "year" from "cars" where "cars"."year" not between $1 and $2"#);
/// ```
pub fn not_between<V, S, I, J, K>(
    left: impl ColumnOrExpr<V, S, I>,
    min: impl Operand<V, S, J>,
    max: impl Operand<V, S, K>,
) -> Condition<S> {
    range_test(left, " not between ", min, max)
}

/// `((a) and (b) and ..)`: every condition holds.
///
/// Takes an array, a `Vec` or any iterator of conditions. Empty conditions
/// are dropped, a single condition renders bare, and no conditions give an
/// empty condition, as in Drizzle: a select then has no `where` clause, and
/// an update or a delete returns an error. So a list of optional filters
/// needs no special case in a select:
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
/// let (sql, _) = select(())
///     .from(orders)
///     .where_(and([gt(orders.id, 10), gt(orders.total_cents, 1000)]))
///     .to_sql();
/// assert_eq!(
///     sql,
///     r#"select "id", "total_cents" from "orders" where (("orders"."id" > $1) and ("orders"."total_cents" > $2))"#
/// );
///
/// let min_total: Option<i64> = None;
/// let mut filters = Vec::new();
/// if let Some(min_total) = min_total {
///     filters.push(gt(orders.total_cents, min_total));
/// }
/// let (sql, _) = select(()).from(orders).where_(and(filters)).to_sql();
/// assert_eq!(sql, r#"select "id", "total_cents" from "orders""#);
/// ```
pub fn and<S>(conditions: impl IntoIterator<Item = Condition<S>>) -> Condition<S> {
    join_conditions(conditions, ") and (")
}

/// `((a) or (b) or ..)`: at least one condition holds.
///
/// Handles empty and single conditions as [`and`] does, but an `or` of an empty
/// list matches nothing, `1 = 0`, as [`in_array`] does. Drizzle drops it, and an
/// update or a delete with another condition beside it would then change more
/// rows. For optional filters that may all be missing, use [`and`] or
/// [`if_`](Condition::if_).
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
///     .where_(or([eq(users.id, 1), eq(users.id, 2)]))
///     .to_sql();
/// assert_eq!(
///     sql,
///     r#"select "id" from "users" where (("users"."id" = $1) or ("users"."id" = $2))"#
/// );
/// ```
pub fn or<S>(conditions: impl IntoIterator<Item = Condition<S>>) -> Condition<S> {
    let mut conditions = conditions.into_iter().peekable();
    if conditions.peek().is_none() {
        return never();
    }
    join_conditions(conditions, ") or (")
}

/// `not (condition)`: the condition does not hold. An empty condition stays
/// empty, as in Drizzle.
///
/// It also takes a `bool` column, as `not "users"."active"`. For an
/// `Option<bool>` column, write `eq(users.active, false)`.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     active: bool,
/// }
///
/// let (sql, _) = select((users.id,)).from(users).where_(not(eq(users.id, 1))).to_sql();
/// assert_eq!(sql, r#"select "id" from "users" where not ("users"."id" = $1)"#);
///
/// let (sql, _) = select((users.id,)).from(users).where_(not(users.active)).to_sql();
/// assert_eq!(sql, r#"select "id" from "users" where not "users"."active""#);
/// ```
pub fn not<S, I>(condition: impl ColumnOrExpr<bool, S, I>) -> Condition<S> {
    let condition = condition.into_sql();
    if condition.is_empty() {
        return and([]);
    }
    let mut sql = Sql::default();
    sql.push_text("not ");
    if condition.as_column_name().is_some() {
        sql.append(condition);
    } else {
        sql.append(condition.in_parentheses());
    }
    Condition::operation(sql)
}

/// The left side of an operator.
fn left_side<V, S, I>(operand: impl ColumnOrExpr<V, S, I>) -> Sql {
    sql_or_null(operand).into_operand()
}

/// Joins the non-empty conditions with `separator`, each in parentheses, as
/// Drizzle's `joinConditions` does (`conditions.ts:92`).
fn join_conditions<S>(
    conditions: impl IntoIterator<Item = Condition<S>>,
    separator: &'static str,
) -> Condition<S> {
    let mut parts: Vec<Sql> = conditions
        .into_iter()
        .filter_map(Condition::into_sql)
        .collect();
    if parts.len() <= 1 {
        return Condition::new(parts.pop().unwrap_or_default());
    }
    let mut sql = Sql::default();
    sql.push_text("((");
    for (index, part) in parts.into_iter().enumerate() {
        if index > 0 {
            sql.push_text(separator);
        }
        sql.append(part);
    }
    sql.push_text("))");
    Condition::new(sql)
}

/// The condition that no row matches.
fn never<S>() -> Condition<S> {
    let mut sql = Sql::default();
    sql.push_text("1 = 0");
    Condition::operation(sql)
}

/// `left in (a, b, ..)`, or `not in` when `negated`. For no values it is a
/// condition that no row, or every row, matches (`conditions.ts:298`).
fn list_test<V, S, I, J, L: InArrayList<V, S, J>>(
    left: impl ColumnOrExpr<V, S, I>,
    values: L,
    negated: bool,
) -> Condition<S> {
    let Some(values) = values.into_list() else {
        if !negated {
            return never();
        }
        let mut sql = Sql::default();
        sql.push_text("1 = 1");
        return Condition::operation(sql);
    };
    let operator = if negated { L::NOT_IN } else { L::IN };
    let mut sql = left_side(left);
    sql.push_text(operator);
    sql.append(values);
    Condition::operation(sql)
}

/// `(operand <test>`, where `test` ends with the closing parenthesis. The test of an empty
/// condition is empty too: `null is null` would match every row.
fn null_test<V, S, I>(operand: impl ColumnOrExpr<V, S, I>, test: &'static str) -> Condition<S> {
    let operand = operand.into_sql();
    if operand.is_empty() {
        return and([]);
    }
    let mut sql = Sql::default();
    sql.push_text("(");
    sql.append(operand.into_operand());
    sql.push_text(test);
    Condition::new(sql)
}

/// `left <operator> min and max`, where `operator` is ` between ` or
/// ` not between ` (`conditions.ts:486`, `:527`).
fn range_test<V, S, I, J, K>(
    left: impl ColumnOrExpr<V, S, I>,
    operator: &'static str,
    min: impl Operand<V, S, J>,
    max: impl Operand<V, S, K>,
) -> Condition<S> {
    let mut sql = left_side(left);
    sql.push_text(operator);
    min.append_to(&mut sql);
    sql.push_text(" and ");
    max.append_to(&mut sql);
    Condition::operation(sql)
}

/// `left <operator> right`. The right side's type `R` is `V` for a
/// comparison and `String` for a pattern match.
fn compare<V, R, S, I, J>(
    left: impl ColumnOrExpr<V, S, I>,
    operator: &'static str,
    right: impl Operand<R, S, J>,
) -> Condition<S> {
    let mut sql = left_side(left);
    sql.push_text(operator);
    right.append_to(&mut sql);
    Condition::operation(sql)
}
