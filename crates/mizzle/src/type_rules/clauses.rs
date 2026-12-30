//! Which clauses of a select go together: only some can follow a set operator
//! ([`OneSelect`]), and a row lock cannot both fail and skip ([`Waits`]).
//! [`RowLimit`] is what `limit` and `offset` take.

use crate::{IntoValue, Placeholder, Value, WithMany};

/// The query with the column list `Self` is one select, not several combined by
/// a set operator such as [`union`](crate::Select::union). Postgres allows most
/// clauses only in one select: `()`, the tuple of a column list and [`WithMany`]
/// implement this, [`Combined`](crate::Combined) does not.
#[diagnostic::on_unimplemented(
    message = "only `order_by`, `limit`, `offset` and further set operators can follow a set operator such as `union`",
    label = "call this on each side, before the set operator",
    note = "to filter the combined rows, read them as a subquery: `select(()).from(query.as_(table))`"
)]
pub trait OneSelect {}

impl OneSelect for () {}

impl<C, Q, R> OneSelect for WithMany<C, Q, R> {}

macro_rules! one_select_for_tuple {
    ($($field:ident),+) => {
        impl<$($field),+> OneSelect for ($($field,)+) {}
    };
}

one_select_for_tuple!(A);
one_select_for_tuple!(A, B);
one_select_for_tuple!(A, B, C);
one_select_for_tuple!(A, B, C, D);
one_select_for_tuple!(A, B, C, D, E);
one_select_for_tuple!(A, B, C, D, E, F);
one_select_for_tuple!(A, B, C, D, E, F, G);
one_select_for_tuple!(A, B, C, D, E, F, G, H);
one_select_for_tuple!(A, B, C, D, E, F, G, H, I);
one_select_for_tuple!(A, B, C, D, E, F, G, H, I, J);
one_select_for_tuple!(A, B, C, D, E, F, G, H, I, J, K);
one_select_for_tuple!(A, B, C, D, E, F, G, H, I, J, K, L);
one_select_for_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M);
one_select_for_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M, N);
one_select_for_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M, N, O);
one_select_for_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P);

/// The right side of a set operator such as [`union`](crate::Select::union)
/// returns rows of the type `Self`, which must be `Left`, the row type of the
/// left side.
#[diagnostic::on_unimplemented(
    message = "the sides of a set operator return different rows: `{Left}` and `{Self}`",
    label = "this side returns `{Self}`",
    note = "both sides list the same types in the same order",
    note = "to make a column nullable, list it as `sql!(Option<Type>, \"{{}}\", column)`"
)]
pub trait SameRows<Left> {}

impl<Row> SameRows<Row> for Row {}

/// The right side of a set operator names the outer tables `Self`
/// ([`FromSet::Outer`](crate::FromSet::Outer)), which must be `Left`, those of
/// the left side.
#[diagnostic::on_unimplemented(
    message = "the sides of a set operator name different outer tables",
    label = "call `.correlated_with(table)` on both sides, for the same tables in the same order"
)]
pub trait SameOuterTables<Left> {}

impl<Tables> SameOuterTables<Tables> for Tables {}

/// State of a [`RowLock`](crate::RowLock): the query waits for rows that
/// another transaction has locked.
#[derive(Debug, Clone, Copy)]
pub struct Waits;

/// State of a [`RowLock`](crate::RowLock) after `no_wait` or `skip_locked`:
/// the query does not wait for locked rows.
#[derive(Debug, Clone, Copy)]
pub struct NeverWaits;

/// The number of rows that [`limit`](crate::Select::limit) or
/// [`offset`](crate::Select::offset) takes: an `i64`, or a [`Placeholder`] of one
/// in a [prepared](crate::Prepared) query.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a number of rows",
    label = "`limit` and `offset` take an `i64`, or a placeholder of one"
)]
pub trait RowLimit {
    /// The parameter to send.
    fn into_param(self) -> Value;
}

impl RowLimit for i64 {
    fn into_param(self) -> Value {
        self.into_value()
    }
}

impl RowLimit for Placeholder<i64> {
    fn into_param(self) -> Value {
        self.into_param()
    }
}
