//! [`FromSet`]: the tables a select reads, one table or a tuple of
//! [`JoinedTable`]s, and how a result row decodes into their structs.
//! [`Join`]: the FROM set each kind of join gives. [`UpdateSource`]: the FROM
//! set of an update.
//!
//! A FROM set is a type: `UserTable` for `select(()).from(users)`, and a tuple
//! such as `(UserTable, Option<CityTable>)` after a join. `Option` marks a
//! table an outer join can leave without a row, so the tuple mirrors the row
//! type it decodes into, `(User, Option<City>)`. Each further join adds one
//! table to the tuple, up to sixteen. Queries carry the FROM set as their type
//! parameter `S`, which is also what the scope rules in
//! [`type_rules`](crate::type_rules) check columns against.

use crate::{
    DatabaseRow, DecodeError, FromRow, FromValue, FromValueError, Group, GroupRow, RowField, Table,
    TableInfo, ValueRef,
};

/// The tables a select reads from, in FROM and join order, and the row type
/// a result row decodes into.
///
/// Implemented for every [`Table`] (rows decode into its struct) and for
/// tuples of two to sixteen [`JoinedTable`]s, which the join methods of
/// [`Select`](crate::Select) produce.
///
/// ```
/// use mizzle::FromSet;
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
/// }
///
/// #[derive(Table)]
/// #[table(name = "cities")]
/// struct City {
///     id: i32,
/// }
///
/// fn row_of<S: FromSet<Row = R>, R>() {}
/// row_of::<UserTable, User>();
/// row_of::<(UserTable, Option<CityTable>), (User, Option<City>)>();
/// assert_eq!(<(UserTable, CityTable)>::TABLES[1].name, "cities");
/// ```
pub trait FromSet {
    /// What one result row decodes into.
    type Row;

    /// The tables, in FROM and join order. Their columns, in this order,
    /// are the select list of `select(())`.
    const TABLES: &'static [TableInfo];

    /// The tables of outer queries that a subquery names with
    /// [`correlated_with`](crate::Select::correlated_with), as nested pairs
    /// `(B, (A, ()))`. `()` for a query that stands on its own.
    type Outer;

    /// Decodes a row whose columns are every column of
    /// [`TABLES`](Self::TABLES), in order.
    ///
    /// # Errors
    ///
    /// When a column does not decode into its field.
    fn decode_row(row: &impl DatabaseRow) -> Result<Self::Row, DecodeError>;
}

impl<T: Table> FromSet for T {
    type Row = T::Row;

    const TABLES: &'static [TableInfo] = &[TableInfo::of::<T>()];

    type Outer = ();

    fn decode_row(row: &impl DatabaseRow) -> Result<Self::Row, DecodeError> {
        T::Row::from_row(row)
    }
}

/// `FromSet` for a tuple of joined tables, each decoding from the columns
/// after the previous one's.
macro_rules! from_set_for_tuple {
    ($($table:ident),+) => {
        impl<$($table: JoinedTable),+> FromSet for ($($table,)+) {
            type Row = ($($table::Row,)+);

            const TABLES: &'static [TableInfo] = &[$(TableInfo::of::<$table::Table>()),+];

            type Outer = ();

            fn decode_row(row: &impl DatabaseRow) -> Result<Self::Row, DecodeError> {
                let mut next_column = 0;
                // Tuple fields are evaluated left to right, table by table.
                Ok(($($table::decode_at(row, &mut next_column)?,)+))
            }
        }
    };
}

from_set_for_tuple!(A, B);
from_set_for_tuple!(A, B, C);
from_set_for_tuple!(A, B, C, D);
from_set_for_tuple!(A, B, C, D, E);
from_set_for_tuple!(A, B, C, D, E, F);
from_set_for_tuple!(A, B, C, D, E, F, G);
from_set_for_tuple!(A, B, C, D, E, F, G, H);
from_set_for_tuple!(A, B, C, D, E, F, G, H, I);
from_set_for_tuple!(A, B, C, D, E, F, G, H, I, J);
from_set_for_tuple!(A, B, C, D, E, F, G, H, I, J, K);
from_set_for_tuple!(A, B, C, D, E, F, G, H, I, J, K, L);
from_set_for_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M);
from_set_for_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M, N);
from_set_for_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M, N, O);
from_set_for_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P);

/// A [`FromSet`] that one more table `B` can join, and the FROM set each kind
/// of join gives, as Drizzle's `joinsNotNullableMap` sets it
/// (`drizzle-orm/src/pg-core/query-builders/select.ts:356`): `inner` and
/// `cross` add `B`, `left` adds `Option<B>`, `right` makes every earlier table
/// an `Option` and adds `B`, `full` makes every table an `Option`.
///
/// Implemented for a table and for tuples of up to fifteen
/// [`JoinedTable`]s, so a select joins at most sixteen tables. The join
/// methods of [`Select`](crate::Select) use it. User code does not need to
/// name it.
///
/// ```
/// use mizzle::Join;
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
/// }
///
/// #[derive(Table)]
/// #[table(name = "cities")]
/// struct City {
///     id: i32,
/// }
///
/// #[derive(Table)]
/// #[table(name = "pets")]
/// struct Pet {
///     id: i32,
/// }
///
/// fn right_join_of<S: Join<B, Right = R>, B: Table, R>() {}
/// right_join_of::<(UserTable, Option<CityTable>), PetTable, (Option<UserTable>, Option<CityTable>, PetTable)>();
/// ```
///
/// The rows of more than twelve tables are a tuple without `Debug` and
/// `PartialEq`, because std implements them only up to there. Take such a tuple
/// apart in a `let`.
///
/// A seventeenth table does not compile, with rustc's error E0599: "the method
/// `inner_join` exists for struct `Select<(..sixteen tables..)>`, but its
/// trait bounds were not satisfied". Its note asks for the tuple to be a
/// `Table`, because the one-table impl is the only one left that could
/// match.
pub trait Join<B: Table>: FromSet {
    /// The FROM set after `inner join B` or `cross join B`.
    type Inner: FromSet;
    /// The FROM set after `left join B`.
    type Left: FromSet;
    /// The FROM set after `right join B`.
    type Right: FromSet;
    /// The FROM set after `full join B`.
    type Full: FromSet;
}

impl<A: Table, B: Table> Join<B> for A {
    type Inner = (A, B);
    type Left = (A, Option<B>);
    type Right = (Option<A>, B);
    type Full = (Option<A>, Option<B>);
}

/// `Join` for a tuple of joined tables, adding the new table `New` at the end.
macro_rules! join_for_tuple {
    ($($table:ident),+) => {
        impl<$($table: JoinedTable,)+ New: Table> Join<New> for ($($table,)+) {
            type Inner = ($($table,)+ New);
            type Left = ($($table,)+ Option<New>);
            type Right = ($($table::Optional,)+ New);
            type Full = ($($table::Optional,)+ Option<New>);
        }
    };
}

join_for_tuple!(A, B);
join_for_tuple!(A, B, C);
join_for_tuple!(A, B, C, D);
join_for_tuple!(A, B, C, D, E);
join_for_tuple!(A, B, C, D, E, F);
join_for_tuple!(A, B, C, D, E, F, G);
join_for_tuple!(A, B, C, D, E, F, G, H);
join_for_tuple!(A, B, C, D, E, F, G, H, I);
join_for_tuple!(A, B, C, D, E, F, G, H, I, J);
join_for_tuple!(A, B, C, D, E, F, G, H, I, J, K);
join_for_tuple!(A, B, C, D, E, F, G, H, I, J, K, L);
join_for_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M);
join_for_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M, N);
join_for_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M, N, O);

/// The FROM set of an update of table `T`: what `from` and the joins after it
/// add. `T` is not part of it, because Postgres cannot see `T` in the `on` of
/// those joins, and no join can leave `T` without a row.
///
/// Implemented for a table and for tuples of up to fifteen [`JoinedTable`]s, so
/// an update reads at most sixteen tables, its own included. The methods of
/// [`UpdateFrom`](crate::UpdateFrom) use it. User code does not need to name
/// it.
///
/// ```
/// use mizzle::UpdateSource;
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
/// }
///
/// #[derive(Table)]
/// #[table(name = "cities")]
/// struct City {
///     id: i32,
/// }
///
/// fn tables_of<F: UpdateSource<UserTable, AllTables = S>, S>() {}
/// tables_of::<CityTable, (UserTable, CityTable)>();
/// ```
pub trait UpdateSource<T: Table>: FromSet {
    /// `T` followed by the tables of the FROM set: what `set`, `where_` and
    /// `returning` can use.
    type AllTables: FromSet;
}

impl<T: Table, A: Table> UpdateSource<T> for A {
    type AllTables = (T, A);
}

/// `UpdateSource` for a tuple of joined tables, with the updated table put
/// before them.
macro_rules! update_source_for_tuple {
    ($($table:ident),+) => {
        impl<Updated: Table, $($table: JoinedTable),+> UpdateSource<Updated> for ($($table,)+) {
            type AllTables = (Updated, $($table,)+);
        }
    };
}

update_source_for_tuple!(A, B);
update_source_for_tuple!(A, B, C);
update_source_for_tuple!(A, B, C, D);
update_source_for_tuple!(A, B, C, D, E);
update_source_for_tuple!(A, B, C, D, E, F);
update_source_for_tuple!(A, B, C, D, E, F, G);
update_source_for_tuple!(A, B, C, D, E, F, G, H);
update_source_for_tuple!(A, B, C, D, E, F, G, H, I);
update_source_for_tuple!(A, B, C, D, E, F, G, H, I, J);
update_source_for_tuple!(A, B, C, D, E, F, G, H, I, J, K);
update_source_for_tuple!(A, B, C, D, E, F, G, H, I, J, K, L);
update_source_for_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M);
update_source_for_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M, N);
update_source_for_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M, N, O);

/// One table of a join's [`FromSet`] tuple: the table `T` itself, or
/// `Option<T>` when an outer join can leave it without a row.
///
/// An `Option<T>` decodes into `None` when every column of `T` in the row is
/// `NULL`, as Drizzle nullifies a joined table's object
/// (`drizzle-orm/src/utils.ts:17`).
pub trait JoinedTable {
    /// The table.
    type Table: Table;

    /// What the table's columns in a row decode into: the table's struct,
    /// or an `Option` of it.
    type Row;

    /// The same table as an `Option`, which a later `right` or `full` join
    /// makes it: `Option<T>` for both `T` and `Option<T>`.
    type Optional: JoinedTable<Table = Self::Table>;

    /// What a single column of type `V` reads as: `V` for the table itself,
    /// [`V::Nullable`](FromValue::Nullable) for an `Option` of it, as
    /// Drizzle's `ApplyNullability` types it
    /// (`drizzle-orm/src/query-builders/select.types.ts:12`).
    type Value<V: FromValue>: FromValue;

    /// What a group of the table's columns reads as: `G`, or `Option<G>`
    /// for an `Option` of the table.
    type Group<G: GroupRow>: RowField;

    /// Decodes the table's columns, which start at column `*next_column` of
    /// `row`, and moves `next_column` past them, to the next table's first
    /// column.
    ///
    /// # Errors
    ///
    /// When a column does not decode into its field.
    fn decode_at(row: &impl DatabaseRow, next_column: &mut usize)
    -> Result<Self::Row, DecodeError>;
}

impl<T: Table> JoinedTable for T {
    type Table = T;
    type Row = T::Row;
    type Optional = Option<T>;
    type Value<V: FromValue> = V;
    type Group<G: GroupRow> = Group<G>;

    fn decode_at(
        row: &impl DatabaseRow,
        next_column: &mut usize,
    ) -> Result<Self::Row, DecodeError> {
        decode_columns(row, next_column, T::COLUMNS.len())
    }
}

impl<T: Table> JoinedTable for Option<T> {
    type Table = T;
    type Row = Option<T::Row>;
    type Optional = Self;
    type Value<V: FromValue> = V::Nullable;
    type Group<G: GroupRow> = Option<Group<G>>;

    fn decode_at(
        row: &impl DatabaseRow,
        next_column: &mut usize,
    ) -> Result<Self::Row, DecodeError> {
        decode_nullable_columns(row, next_column, T::COLUMNS.len())
    }
}

/// Decodes the `count` columns from `*next_column` on into `R`, and moves
/// `next_column` past them.
pub(crate) fn decode_columns<R: FromRow>(
    row: &impl DatabaseRow,
    next_column: &mut usize,
    count: usize,
) -> Result<R, DecodeError> {
    let offset = *next_column;
    *next_column += count;
    R::from_row(&OffsetRow { row, offset })
}

/// Like [`decode_columns`], but `None` when every one of the columns is
/// `NULL`.
pub(crate) fn decode_nullable_columns<R: FromRow>(
    row: &impl DatabaseRow,
    next_column: &mut usize,
    count: usize,
) -> Result<Option<R>, DecodeError> {
    let mut columns = *next_column..*next_column + count;
    let all_null = columns.all(|index| matches!(row.value(index), Ok(ValueRef::Null)));
    if all_null {
        *next_column += count;
        return Ok(None);
    }
    decode_columns(row, next_column, count).map(Some)
}

/// A row seen from column `offset` on, so a table's [`FromRow`] reads its
/// own columns from index 0.
struct OffsetRow<'r, R> {
    row: &'r R,
    offset: usize,
}

impl<R: DatabaseRow> DatabaseRow for OffsetRow<'_, R> {
    fn value(&self, index: usize) -> Result<ValueRef<'_>, FromValueError> {
        self.row.value(self.offset + index)
    }

    fn column_name(&self, index: usize) -> &str {
        self.row.column_name(self.offset + index)
    }
}
