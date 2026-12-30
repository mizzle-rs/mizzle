//! Functions that compute a new text from a text column: [`concat`] and the
//! forms of `substring`, ported from Drizzle's `pg-core/expressions.ts`.
//!
//! Drizzle's `substring(column, options)` has three shapes of `options`. Here
//! each one is a function: [`substring_from`], [`substring_for`] and
//! [`substring_from_for`] cut by position, [`substring_from_pattern`] and
//! [`substring_similar`] by a pattern.
//!
//! The result is an `Option` when the text on the left is one
//! ([`Text::Output`]). An argument that is `NULL` also makes the result `NULL`.
//! When one can be, name the type with [`sql!`](crate::sql!), because a `NULL`
//! does not decode into a `String`:
//! `sql!(Option<String>, "{}", concat(users.first, users.nickname))`.

use crate::type_rules::{ColumnOrExpr, Operand, Text, sql_or_null};
use crate::{Expr, Sql};

/// `left || right`: the two texts joined.
///
/// `right` is a string, a text column or a [`sql!`](crate::sql!). If it is
/// `NULL`, so is the result, which then does not decode into a `String`: list it
/// as `sql!(Option<String>, "{}", concat(..))`.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     first: String,
///     last: String,
/// }
///
/// let full_name: Expr<String, UserTable> = concat(concat(users.first, " "), users.last);
/// let query = select((full_name,)).from(users);
/// assert_eq!(query.to_sql().0, r#"select "first" || $1 || "last" from "users""#);
/// ```
pub fn concat<V: Text, S, I, J>(
    left: impl ColumnOrExpr<V, S, I>,
    right: impl Operand<String, S, J>,
) -> Expr<V::Output, S> {
    let mut sql = sql_or_null(left);
    sql.push_text(" || ");
    right.append_to(&mut sql);
    Expr::new(sql)
}

/// `substring(text from start)`: the text from the character `start` on, where
/// the first character is 1. Drizzle's `substring(column, { from })`.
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
/// // `Johnathan` gives `hnathan`.
/// let (sql, params) = select((substring_from(users.name, 3),)).from(users).to_sql();
/// assert_eq!(sql, r#"select substring("name" from ($1)::integer) from "users""#);
/// assert_eq!(params, [Value::I32(3)]);
/// ```
pub fn substring_from<V: Text, S, I, J>(
    text: impl ColumnOrExpr<V, S, I>,
    start: impl Operand<i32, S, J>,
) -> Expr<V::Output, S> {
    let mut sql = open_substring(text);
    push_position(&mut sql, " from (", start);
    close_substring(sql)
}

/// `substring(text for count)`: the first `count` characters. Drizzle's
/// `substring(column, { for })`. A negative `count` is an error of Postgres.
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
/// // `Johnathan` gives `Jo`.
/// let (sql, _) = select((substring_for(users.name, 2),)).from(users).to_sql();
/// assert_eq!(sql, r#"select substring("name" for ($1)::integer) from "users""#);
/// ```
pub fn substring_for<V: Text, S, I, J>(
    text: impl ColumnOrExpr<V, S, I>,
    count: impl Operand<i32, S, J>,
) -> Expr<V::Output, S> {
    let mut sql = open_substring(text);
    push_position(&mut sql, " for (", count);
    close_substring(sql)
}

/// `substring(text from start for count)`: `count` characters from the
/// character `start` on, where the first character is 1. Drizzle's
/// `substring(column, { from, for })`.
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
/// // `Johnathan` gives `ohn`.
/// let (sql, _) = select((substring_from_for(users.name, 2, 3),)).from(users).to_sql();
/// assert_eq!(
///     sql,
///     r#"select substring("name" from ($1)::integer for ($2)::integer) from "users""#
/// );
/// ```
pub fn substring_from_for<V: Text, S, I, J, K>(
    text: impl ColumnOrExpr<V, S, I>,
    start: impl Operand<i32, S, J>,
    count: impl Operand<i32, S, K>,
) -> Expr<V::Output, S> {
    let mut sql = open_substring(text);
    push_position(&mut sql, " from (", start);
    push_position(&mut sql, " for (", count);
    close_substring(sql)
}

/// `substring(text from pattern)`: the part that matches a POSIX regular
/// expression, or its first group in parentheses. `None` when nothing matches.
/// Drizzle's `substring(column, { fromPattern })`.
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
/// // `Johnathan` gives `t`, the character after the first `a`.
/// let part: Expr<Option<String>, UserTable> = substring_from_pattern(users.name, "a(.)");
/// let query = select((part,)).from(users);
/// assert_eq!(query.to_sql().0, r#"select substring("name" from $1) from "users""#);
/// ```
pub fn substring_from_pattern<V: Text, S, I, J>(
    text: impl ColumnOrExpr<V, S, I>,
    pattern: impl Operand<String, S, J>,
) -> Expr<Option<String>, S> {
    let mut sql = open_substring(text);
    sql.push_text(" from ");
    pattern.append_to(&mut sql);
    close_substring(sql)
}

/// `substring(text similar pattern escape escape)`: the part of the text that a
/// SQL regular expression marks. `None` when the whole text does not match.
/// Drizzle's `substring(column, { similar, escape })`.
///
/// The escape character followed by `"` stands before and after the marked part.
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
/// // `Johnathan` gives `Jo`.
/// let first_two = substring_similar(users.name, r##"%#"J_#"%"##, "#");
/// let (sql, _) = select((first_two,)).from(users).to_sql();
/// assert_eq!(sql, r#"select substring("name" similar $1 escape $2) from "users""#);
/// ```
pub fn substring_similar<V: Text, S, I, J, K>(
    text: impl ColumnOrExpr<V, S, I>,
    pattern: impl Operand<String, S, J>,
    escape: impl Operand<String, S, K>,
) -> Expr<Option<String>, S> {
    let mut sql = open_substring(text);
    sql.push_text(" similar ");
    pattern.append_to(&mut sql);
    sql.push_text(" escape ");
    escape.append_to(&mut sql);
    close_substring(sql)
}

fn open_substring<V, S, I>(text: impl ColumnOrExpr<V, S, I>) -> Sql {
    let mut sql = Sql::default();
    sql.push_text("substring(");
    sql.append(sql_or_null(text));
    sql
}

/// Appends `<keyword> (position)::integer`, where `keyword` ends with the
/// opening parenthesis. Without the cast, Postgres reads a parameter after
/// `from` as a pattern.
fn push_position<S, I>(sql: &mut Sql, keyword: &'static str, position: impl Operand<i32, S, I>) {
    sql.push_text(keyword);
    position.append_to(sql);
    sql.push_text(")::integer");
}

fn close_substring<V, S>(mut sql: Sql) -> Expr<V, S> {
    sql.push_text(")");
    Expr::new(sql)
}
