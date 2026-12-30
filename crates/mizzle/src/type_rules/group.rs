//! What a group in a column list reads as: [`GroupValue`]. A group, such as
//! `(cities.id, cities.name)`, is an `Option` when all its columns are of one
//! table that an outer join can leave without a row. So the compiler has to
//! find out whether the columns share a table:
//!
//! 1. Each field says where it comes from ([`GroupField::Table`]): a column
//!    from [`OneTable<J, I>`](OneTable), an expression from [`NoTable`].
//! 2. [`GroupTables`] adds these up, field by field, with [`AddTable`]. The sum
//!    is `NoTable`, `OneTable<J, I>` when every column has the same position
//!    `I`, or [`SeveralTables`].
//! 3. [`GroupValue`] turns the sum into the type that the group reads as.

use core::marker::PhantomData;

use crate::type_rules::{At, InScope, Nested};
use crate::{
    Column, Expr, FromValue, Group, GroupRow, JoinedTable, RowField, SelectedField, Table,
};

/// One field of a group in a [column list](crate::ColumnList), in a query whose
/// FROM set is `S`: a column of a table in `S`, or an [`Expr`] such as a typed
/// [`sql!`](crate::sql!). `I` is the marker of [`SelectedField`].
///
/// A group holds no whole table and no further group.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be in a group of a query from `{S}`",
    label = "a group holds only columns of tables in this query and `sql!` expressions"
)]
pub trait GroupField<S, I>: SelectedField<S, I, Value: FromValue> {
    /// What the field reads as in a group of one table. The `Option` of an
    /// outer join is then around the whole group, so this is the column's own
    /// type.
    type Own: FromValue;

    /// Where the field comes from: [`OneTable`] or [`NoTable`].
    type Table;
}

impl<T: Table + InScope<S, I>, V: FromValue, K, S, I> GroupField<S, I> for Column<T, V, K> {
    type Own = V;
    type Table = OneTable<T::Joined, I>;
}

impl<V: FromValue, S> GroupField<S, Nested> for Expr<V, S> {
    type Own = V;
    type Table = NoTable;
}

/// The tables of a group: none, as every field is an expression.
#[derive(Debug, Clone, Copy)]
pub struct NoTable;

/// The tables of a group: every column is of the [`JoinedTable`] `J`, at
/// position `I` of the FROM set.
#[derive(Debug, Clone, Copy)]
pub struct OneTable<J, I>(PhantomData<fn() -> (J, I)>);

/// The tables of a group: its columns are of more than one table.
#[derive(Debug, Clone, Copy)]
pub struct SeveralTables;

/// The tables of a whole group, from the [`GroupField::Table`] of each field.
/// `Self` is the list of them as nested pairs: `(A, (B, (C, ())))`.
pub trait GroupTables {
    /// [`NoTable`], [`OneTable`] or [`SeveralTables`].
    type Sum;
}

impl GroupTables for () {
    type Sum = NoTable;
}

impl<Field, Rest: GroupTables> GroupTables for (Field, Rest)
where
    Field: AddTable<Rest::Sum>,
{
    type Sum = Field::Sum;
}

/// Adds the table of one field, `Self`, to the tables of the fields after
/// it, `Rest`.
pub trait AddTable<Rest> {
    /// [`NoTable`], [`OneTable`] or [`SeveralTables`].
    type Sum;
}

impl<Rest> AddTable<Rest> for NoTable {
    type Sum = Rest;
}

impl<J, I> AddTable<NoTable> for OneTable<J, I> {
    type Sum = Self;
}

impl<J, I> AddTable<SeveralTables> for OneTable<J, I> {
    type Sum = SeveralTables;
}

/// `AddTable` for two columns: the same position is the same table, and two
/// positions are two tables. Rust cannot say "`I` is not `K`", so every pair
/// of positions gets an impl.
macro_rules! add_table_for_positions {
    ($position:literal $(, $other:literal)*) => {
        impl<J> AddTable<OneTable<J, At<$position>>> for OneTable<J, At<$position>> {
            type Sum = Self;
        }
        $(
            impl<J, K> AddTable<OneTable<K, At<$other>>> for OneTable<J, At<$position>> {
                type Sum = SeveralTables;
            }
            impl<J, K> AddTable<OneTable<K, At<$position>>> for OneTable<J, At<$other>> {
                type Sum = SeveralTables;
            }
        )*
        add_table_for_positions!($($other),*);
    };
    () => {};
}

add_table_for_positions!(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15);

/// What a group reads as, given its tables (`Self`), as Drizzle's
/// `SelectPartialResult` types it
/// (`drizzle-orm/src/query-builders/select.types.ts:46`).
///
/// `Own` is the tuple of the fields' own types, and `Listed` the tuple of
/// what they read as outside a group, where a column of an outer-joined
/// table is an `Option`.
pub trait GroupValue<Own, Listed> {
    /// [`Group`], or an `Option` of it for an outer-joined table.
    type Value: RowField;
}

impl<Own: GroupRow, Listed> GroupValue<Own, Listed> for NoTable {
    type Value = Group<Own>;
}

impl<J: JoinedTable, I, Own: GroupRow, Listed> GroupValue<Own, Listed> for OneTable<J, I> {
    type Value = J::Group<Own>;
}

impl<Own, Listed: GroupRow> GroupValue<Own, Listed> for SeveralTables {
    type Value = Group<Listed>;
}
