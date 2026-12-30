//! [`RowField`]: how one field of a column list decodes from a result row.
//! A field takes one column (a value) or several (a [`Group`] or a
//! [`WholeTable`]).

use core::marker::PhantomData;

use crate::from_set::{decode_columns, decode_nullable_columns};
use crate::{DatabaseRow, DecodeError, FromRow, FromValue, JoinedTable, SelectRow, Table};

/// One field of a row that a query with a [column list](crate::ColumnList)
/// returns: a value, a [`Group`], an `Option` of a group, or a
/// [`WholeTable`].
///
/// A tuple of these is the [`Selection::Row`](crate::Selection::Row) of a
/// column list. `Group` and `WholeTable` stand in that type only to say how
/// to decode: the rows hold plain tuples and structs.
///
/// ```
/// use mizzle::{Group, RowField, WholeTable};
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
/// }
///
/// fn reads_as<F: RowField<Value = V>, V>() {}
/// reads_as::<i32, i32>();
/// reads_as::<Group<(i32, String)>, (i32, String)>();
/// reads_as::<Option<Group<(i32, String)>>, Option<(i32, String)>>();
/// reads_as::<WholeTable<UserTable>, User>();
/// reads_as::<WholeTable<Option<UserTable>>, Option<User>>();
/// ```
pub trait RowField {
    /// What the field reads as.
    type Value;

    /// How many columns the field reads.
    const COLUMN_COUNT: usize;

    /// Decodes the field's columns, which start at column `*next_column` of
    /// `row`, and moves `next_column` past them.
    ///
    /// # Errors
    ///
    /// When a column does not decode into its value.
    fn decode_at(
        row: &impl DatabaseRow,
        next_column: &mut usize,
    ) -> Result<Self::Value, DecodeError>;
}

impl<V: FromValue> RowField for V {
    type Value = V;

    const COLUMN_COUNT: usize = 1;

    fn decode_at(row: &impl DatabaseRow, next_column: &mut usize) -> Result<V, DecodeError> {
        let index = *next_column;
        *next_column += 1;
        row.decode(index, row.column_name(index))
    }
}

/// A group in a column list, such as `(cities.id, cities.name)`, that reads
/// as the tuple `G`. An `Option<Group<G>>` reads as `None` when every column
/// of the group is `NULL` (see [`RowField`]).
#[derive(Debug, Clone, Copy)]
pub struct Group<G>(PhantomData<fn() -> G>);

/// The tuple of values a [`Group`] reads as: 1 to 16 [`FromValue`] types.
///
/// ```
/// use mizzle::{FromRow, GroupRow};
///
/// fn columns_of<G: GroupRow>() -> usize {
///     G::COLUMN_COUNT
/// }
/// assert_eq!(columns_of::<(i32, String)>(), 2);
/// ```
pub trait GroupRow: FromRow {}

impl<G: GroupRow> RowField for Group<G> {
    type Value = G;

    const COLUMN_COUNT: usize = G::COLUMN_COUNT;

    fn decode_at(row: &impl DatabaseRow, next_column: &mut usize) -> Result<G, DecodeError> {
        decode_columns(row, next_column, G::COLUMN_COUNT)
    }
}

impl<G: GroupRow> RowField for Option<Group<G>> {
    type Value = Option<G>;

    const COLUMN_COUNT: usize = G::COLUMN_COUNT;

    fn decode_at(
        row: &impl DatabaseRow,
        next_column: &mut usize,
    ) -> Result<Option<G>, DecodeError> {
        decode_nullable_columns(row, next_column, G::COLUMN_COUNT)
    }
}

/// A whole table in a column list, such as `cities`. `J` is the table, or an
/// `Option` of it when an outer join can leave it without a row, and the
/// field reads as the table's struct or an `Option` of it (see
/// [`RowField`]).
#[derive(Debug, Clone, Copy)]
pub struct WholeTable<J>(PhantomData<fn() -> J>);

impl<J: JoinedTable> RowField for WholeTable<J> {
    type Value = J::Row;

    const COLUMN_COUNT: usize = J::Table::COLUMNS.len();

    fn decode_at(row: &impl DatabaseRow, next_column: &mut usize) -> Result<J::Row, DecodeError> {
        J::decode_at(row, next_column)
    }
}

// For tuples of 1 to 16 fields: `SelectRow` for the row of a column list, and
// `GroupRow` for a group of values.
macro_rules! tuple_row {
    ($($field:ident),+) => {
        impl<S, $($field: RowField),+> SelectRow<S> for ($($field,)+) {
            type Row = ($($field::Value,)+);

            const COLUMN_COUNT: usize = 0 $(+ $field::COLUMN_COUNT)+;

            fn decode_row(row: &impl DatabaseRow) -> Result<Self::Row, DecodeError> {
                let mut next_column = 0;
                // Tuple fields are evaluated left to right, column by column.
                Ok(($($field::decode_at(row, &mut next_column)?,)+))
            }
        }

        impl<$($field: FromValue),+> GroupRow for ($($field,)+) {}
    };
}

tuple_row!(A);
tuple_row!(A, B);
tuple_row!(A, B, C);
tuple_row!(A, B, C, D);
tuple_row!(A, B, C, D, E);
tuple_row!(A, B, C, D, E, F);
tuple_row!(A, B, C, D, E, F, G);
tuple_row!(A, B, C, D, E, F, G, H);
tuple_row!(A, B, C, D, E, F, G, H, I);
tuple_row!(A, B, C, D, E, F, G, H, I, J);
tuple_row!(A, B, C, D, E, F, G, H, I, J, K);
tuple_row!(A, B, C, D, E, F, G, H, I, J, K, L);
tuple_row!(A, B, C, D, E, F, G, H, I, J, K, L, M);
tuple_row!(A, B, C, D, E, F, G, H, I, J, K, L, M, N);
tuple_row!(A, B, C, D, E, F, G, H, I, J, K, L, M, N, O);
tuple_row!(A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P);
