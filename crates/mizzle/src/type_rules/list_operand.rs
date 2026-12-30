//! The right sides that can be a list of values: [`InArrayList`] for
//! [`in_array`](crate::in_array), and [`ArrayOperand`] for the array operators.
//! [`RightSide`] tells a list from a query or a column.

use crate::type_rules::operand::append_operand_expr;
use crate::type_rules::{
    Array, ComparableRows, InScope, ListInScope, Nested, Operand, OuterTables, Param,
};
use crate::{Column, Combined, Expr, FromSet, IntoValue, Placeholder, Select, Sql, Table, Value};

/// The right side of [`in_array`](crate::in_array) or of an array operator,
/// sorted by its [`Kind`](RightSide::Kind): a list of values, or anything that
/// stands for one, such as a query.
///
/// The kind picks the one impl of [`InArrayList`] or [`ArrayOperand`] that can
/// apply. With the impls on the types themselves, rustc finds that a wrong
/// query is not a list of values either, and reports that instead of what is
/// wrong in the query.
pub trait RightSide {
    /// [`ListedValues`] for an iterator, or `Self`.
    type Kind;

    /// Wraps a list of values, and returns anything else as it is.
    fn into_kind(self) -> Self::Kind;
}

/// The [`RightSide::Kind`] of an array, a `Vec` or any other iterator.
#[derive(Debug, Clone, Copy)]
pub struct ListedValues<L>(L);

impl<L: IntoIterator> RightSide for L {
    type Kind = ListedValues<L>;

    fn into_kind(self) -> ListedValues<L> {
        ListedValues(self)
    }
}

impl<S, D, C> RightSide for Select<S, D, C> {
    type Kind = Self;

    fn into_kind(self) -> Self {
        self
    }
}

impl<T, V, K> RightSide for Column<T, V, K> {
    type Kind = Self;

    fn into_kind(self) -> Self {
        self
    }
}

impl<V, S> RightSide for Expr<V, S> {
    type Kind = Self;

    fn into_kind(self) -> Self {
        self
    }
}

impl<V> RightSide for Placeholder<V> {
    type Kind = Self;

    fn into_kind(self) -> Self {
        self
    }
}

/// What [`in_array`](crate::in_array) and
/// [`not_in_array`](crate::not_in_array) look for a `V` in, in a query whose
/// FROM set is `S`.
///
/// Implemented for an array, a `Vec` and any other iterator of [`Operand`]s,
/// for a [`Select`] that lists one column or expression of type `V`, with or
/// without `Option`, and for a [`Placeholder`] of a `Vec<V>`. `I` is the marker
/// of the operands, or of the outer tables that the subquery names. It is
/// inferred, user code never names it.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     invited_by: Option<i32>,
/// }
///
/// let hosts = select((users.invited_by,)).from(users);
/// let (sql, _) = select(()).from(users).where_(in_array(users.id, hosts)).to_sql();
/// assert!(sql.ends_with(r#" where "users"."id" in (select "users"."invited_by" from "users")"#));
/// ```
#[diagnostic::on_unimplemented(
    message = "cannot look for a `{V}` in `{Self}`",
    label = "expected a list of `{V}` values, or a subquery with one `{V}` column",
    note = "a subquery lists its column first: `select((column,)).from(table)`"
)]
pub trait InArrayList<V, S, I> {
    /// The operator of `in_array`, with the spaces around it.
    const IN: &'static str = " in ";

    /// The operator of `not_in_array`.
    const NOT_IN: &'static str = " not in ";

    /// The list in parentheses, or `None` when it has no values.
    fn into_list(self) -> Option<Sql>;
}

impl<L, V, S, I> InArrayList<V, S, I> for ListedValues<L>
where
    L: IntoIterator,
    L::Item: Operand<V, S, I>,
{
    fn into_list(self) -> Option<Sql> {
        let mut values = self.0.into_iter().peekable();
        values.peek()?;
        let mut sql = Sql::default();
        sql.push_text("(");
        for (index, value) in values.enumerate() {
            if index > 0 {
                sql.push_text(", ");
            }
            value.append_to(&mut sql);
        }
        sql.push_text(")");
        Some(sql)
    }
}

impl<Q, D, C, V, S, I, J> InArrayList<V, S, (I, J)> for Select<Q, D, C>
where
    Q: FromSet,
    Q::Outer: OuterTables<S, I>,
    C: ListInScope<Q, J, Rows: ComparableRows<V>>,
{
    fn into_list(self) -> Option<Sql> {
        Some(self.into_subquery())
    }
}

// Postgres has no `in $1`. An array that is one parameter needs `any` or `all`,
// which also accept an empty one: it matches no row, or every row, as an empty
// list of values does.
impl<V, S> InArrayList<V, S, Param> for Placeholder<Vec<V>> {
    const IN: &'static str = " = any";
    const NOT_IN: &'static str = " <> all";

    fn into_list(self) -> Option<Sql> {
        let mut sql = Sql::default();
        sql.push_text("(");
        sql.push_param(self.into_param());
        sql.push_text(")");
        Some(sql)
    }
}

/// The right side of an array operator such as
/// [`array_contains`](crate::array_contains), whose left side is an array of
/// `E`, in a query whose FROM set is `S`.
///
/// Implemented for an array, a `Vec` and any other iterator of
/// [`ArrayElement`]s (it becomes one parameter), for a [`Placeholder`] of a
/// `Vec<E>`, for an array column of a table in `S`, for a [`Select`] that lists
/// one array column, and for an [`Expr`]. `I` is the marker of [`Operand`]. It
/// is inferred, user code never names it.
#[diagnostic::on_unimplemented(
    message = "cannot compare an array of `{E}` with `{Self}`",
    label = "expected a list of `{E}` values, or an array column of a table in FROM"
)]
pub trait ArrayOperand<E, S, I> {
    /// Appends the operand to `sql`.
    fn append_to(self, sql: &mut Sql);
}

impl<L, E, S> ArrayOperand<E, S, Param> for ListedValues<L>
where
    L: IntoIterator,
    L::Item: ArrayElement<E>,
{
    fn append_to(self, sql: &mut Sql) {
        let values: Vec<Value> = self.0.into_iter().map(IntoValue::into_value).collect();
        if values.is_empty() {
            sql.push_empty_array();
        } else {
            sql.push_param(Value::Array(values));
        }
    }
}

impl<E, S> ArrayOperand<E, S, Param> for Placeholder<Vec<E>> {
    fn append_to(self, sql: &mut Sql) {
        sql.push_param(self.into_param_with_elements());
    }
}

impl<T, V, K, E, S, I> ArrayOperand<E, S, I> for Column<T, V, K>
where
    T: Table + InScope<S, I>,
    V: Array<Element: SameElement<E>>,
{
    fn append_to(self, sql: &mut Sql) {
        sql.push_column(self);
    }
}

impl<E, S> ArrayOperand<E, S, Nested> for Expr<Vec<E>, S> {
    fn append_to(self, sql: &mut Sql) {
        append_operand_expr(self, sql);
    }
}

impl<Q, D, C, E, S, I, J> ArrayOperand<E, S, (I, J)> for Select<Q, D, C>
where
    Q: FromSet,
    Q::Outer: OuterTables<S, I>,
    C: ListInScope<Q, J, Rows: OneArrayColumn<E>>,
{
    fn append_to(self, sql: &mut Sql) {
        sql.push_subquery(self.into_clauses());
    }
}

/// Arrays of `Self` compare with arrays of `E`, which must be the same type.
#[diagnostic::on_unimplemented(
    message = "cannot compare an array of `{E}` with an array of `{Self}`",
    label = "expected an array of `{E}`"
)]
pub trait SameElement<E> {}

impl<E> SameElement<E> for E {}

/// The rows `Self` of a subquery on the right side of an array operator have
/// one column, an array of `E`.
#[diagnostic::on_unimplemented(
    message = "cannot compare an array of `{E}` with a subquery that returns `{Self}`",
    label = "expected a subquery that lists one array column with elements of the type `{E}`"
)]
pub trait OneArrayColumn<E> {}

impl<V: Array<Element: SameElement<E>>, E> OneArrayColumn<E> for (V,) {}

impl<E, R: OneArrayColumn<E>> OneArrayColumn<E> for Combined<R> {}

/// One value in the list of an array operator, compared with elements of the
/// type `E`: an `E` itself, a `&str` for a `String`, or a value for an `Option`
/// of its type.
#[diagnostic::on_unimplemented(
    message = "cannot look for `{Self}` in an array of `{E}`",
    label = "expected a list of `{E}` values"
)]
pub trait ArrayElement<E>: IntoValue {}

impl<E: IntoValue> ArrayElement<E> for E {}

impl<E: IntoValue> ArrayElement<Option<E>> for E {}

impl ArrayElement<String> for &str {}

impl ArrayElement<Option<String>> for &str {}
