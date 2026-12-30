//! The column list of a select, which is checked when the query is finished:
//! [`ListInScope`]. [`OneColumn`] is for a query that stands for one value.

use core::marker::PhantomData;

use crate::{Combined, FromSet, FromValue, SelectRow, Selection, WholeRows, WithMany};

/// The column list `Self` of a select fits a query whose FROM set is `S`: every
/// table that it names is in scope.
///
/// `select(columns)` comes before `from` and the joins, so it cannot check
/// this. Each method that finishes a query does: the ones that run it
/// ([`all`](crate::Select::all)), [`to_sql`](crate::Select::to_sql), and the
/// ones that make it a part of another query ([`as_`](crate::Select::as_),
/// [`in_array`](crate::in_array), [`union`](crate::Select::union)). So a listed
/// column is an `Option` when any join of the finished query can leave its
/// table without a row.
///
/// Implemented for `()`, which lists every column, for a [`Selection`], for
/// [`WithMany`], a list with rows inside each row, and for
/// [`Combined`](crate::Combined), which stands in place of a list after a set
/// operator. `I` is `()`, or [`Listed`] with the markers of the fields, or
/// [`Parent`]. It is inferred, but a function that takes any query names it:
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::FromSet;
/// use mizzle::type_rules::ListInScope;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
/// }
///
/// fn first<S: FromSet, C: ListInScope<S, I>, I>(query: Select<S, (), C>) -> String {
///     query.limit(1).to_sql().0
/// }
///
/// assert_eq!(first(select((users.id,)).from(users)), r#"select "id" from "users" limit $1"#);
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a tuple of columns or expressions of `{S}`",
    label = "expected a tuple of 1 to 16 columns, `sql!` expressions, tables or groups"
)]
pub trait ListInScope<S, I> {
    /// What one row of the query decodes into.
    type Row;

    /// How a row decodes: [`WholeRows`], the tuple of a [`Selection::Row`],
    /// [`WithMany`] or [`Combined`](crate::Combined).
    type Rows: SelectRow<S, Row = Self::Row>;

    /// The list of the query after a set operator such as
    /// [`union`](crate::Select::union): [`Combined`](crate::Combined).
    type Combined;
}

/// Marker of [`ListInScope`]: the query lists its fields, whose own markers are
/// `I`.
#[derive(Debug, Clone, Copy)]
pub struct Listed<I>(PhantomData<fn() -> I>);

impl<S: FromSet> ListInScope<S, ()> for () {
    type Row = S::Row;
    type Rows = WholeRows;
    type Combined = Combined<WholeRows>;
}

impl<C: Selection<S, I>, S, I> ListInScope<S, Listed<I>> for C {
    type Row = <C::Row as SelectRow<S>>::Row;
    type Rows = C::Row;
    type Combined = Combined<C::Row>;
}

/// Marker of [`ListInScope`]: the query has a list of
/// [`with_many`](crate::Select::with_many) after the column list, whose own marker
/// is `I`.
#[derive(Debug, Clone, Copy)]
pub struct Parent<I>(PhantomData<fn() -> I>);

impl<C, Q, R, S, I> ListInScope<S, Parent<I>> for WithMany<C, Q, R>
where
    C: ListInScope<S, I>,
    Q: FromSet,
    R: SelectRow<Q>,
{
    type Row = (C::Row, Vec<R::Row>);
    type Rows = WithMany<C::Rows, Q, R>;
    type Combined = Combined<Self::Rows>;
}

impl<R: SelectRow<S>, S> ListInScope<S, ()> for Combined<R> {
    type Row = R::Row;
    type Rows = Self;
    type Combined = Self;
}

/// The query with the row type `Self` lists exactly one column or expression,
/// so [`Select::as_value`](crate::Select::as_value) can make it one value of
/// another query.
#[diagnostic::on_unimplemented(
    message = "a subquery used as a value lists exactly one column, this one returns `{Self}`",
    label = "list one column: `select((column,)).from(table)`"
)]
pub trait OneColumn {
    /// The type of the value: an `Option`, because the subquery can find no
    /// row.
    type Value: FromValue;
}

impl<V: FromValue> OneColumn for (V,) {
    type Value = V::Nullable;
}

impl<R: OneColumn> OneColumn for Combined<R> {
    type Value = R::Value;
}
