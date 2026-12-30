//! The array operators [`array_contains`], [`array_contained`] and
//! [`array_overlaps`], ported from Drizzle's `sql/expressions/conditions.ts`.

use crate::type_rules::{Array, ArrayOperand, ColumnOrExpr, RightSide, sql_or_null};
use crate::{Condition, Expr};

/// `column @> list`: the array column contains every value of the list. The
/// order does not matter, and the column can contain more.
///
/// The list is an array, a `Vec` or any iterator of values, sent as one
/// parameter. The right side can also be another array column, a subquery that
/// lists one, or a [`sql!`](crate::sql!).
///
/// An empty list is an error when the query runs
/// ([`QueryError::EmptyArray`](crate::QueryError::EmptyArray)), as in Drizzle:
/// every array contains it, so a forgotten value would match every row. For an
/// optional filter, leave the condition out with [`if_`](Expr::if_).
///
/// `NULL` never matches, neither as the column nor as a value in the list.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "posts")]
/// struct Post {
///     id: i32,
///     tags: Vec<String>,
/// }
///
/// let query = select(()).from(posts).where_(array_contains(posts.tags, ["Typescript", "ORM"]));
/// let (sql, params) = query.to_sql();
/// assert_eq!(sql, r#"select "id", "tags" from "posts" where "posts"."tags" @> $1"#);
/// assert_eq!(params, [vec!["Typescript", "ORM"].into_value()]);
///
/// let wanted: Vec<String> = Vec::new();
/// let any_wanted = !wanted.is_empty();
/// let filter = array_contains(posts.tags, wanted).if_(any_wanted);
/// assert_eq!(select(()).from(posts).where_(filter).to_sql().0, r#"select "id", "tags" from "posts""#);
/// ```
pub fn array_contains<V: Array, S, I, J>(
    left: impl ColumnOrExpr<V, S, I>,
    values: impl RightSide<Kind: ArrayOperand<V::Element, S, J>>,
) -> Condition<S> {
    compare(left, " @> ", values)
}

/// `column <@ list`: the list contains every element of the array column, so
/// the column has no other elements. An empty array in the column matches.
///
/// Takes the same right side as [`array_contains`], and refuses an empty list in
/// the same way. To find the empty arrays, use [`eq`](crate::eq) with an empty
/// `Vec`.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "posts")]
/// struct Post {
///     tags: Vec<String>,
/// }
///
/// let (sql, _) = select(())
///     .from(posts)
///     .where_(array_contained(posts.tags, ["Typescript", "ORM"]))
///     .to_sql();
/// assert_eq!(sql, r#"select "tags" from "posts" where "posts"."tags" <@ $1"#);
/// ```
pub fn array_contained<V: Array, S, I, J>(
    left: impl ColumnOrExpr<V, S, I>,
    values: impl RightSide<Kind: ArrayOperand<V::Element, S, J>>,
) -> Condition<S> {
    compare(left, " <@ ", values)
}

/// `column && list`: the array column contains at least one value of the list.
///
/// Takes the same right side as [`array_contains`], and refuses an empty list in
/// the same way.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "posts")]
/// struct Post {
///     tags: Vec<String>,
/// }
///
/// let (sql, _) = select(())
///     .from(posts)
///     .where_(array_overlaps(posts.tags, ["Typescript", "ORM"]))
///     .to_sql();
/// assert_eq!(sql, r#"select "tags" from "posts" where "posts"."tags" && $1"#);
/// ```
pub fn array_overlaps<V: Array, S, I, J>(
    left: impl ColumnOrExpr<V, S, I>,
    values: impl RightSide<Kind: ArrayOperand<V::Element, S, J>>,
) -> Condition<S> {
    compare(left, " && ", values)
}

fn compare<V: Array, S, I, J>(
    left: impl ColumnOrExpr<V, S, I>,
    operator: &'static str,
    values: impl RightSide<Kind: ArrayOperand<V::Element, S, J>>,
) -> Condition<S> {
    let mut sql = sql_or_null(left);
    sql.push_text(operator);
    values.into_kind().append_to(&mut sql);
    Expr::operation(sql)
}
