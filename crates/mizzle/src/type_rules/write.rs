//! What an insert and an update can write: [`ColumnValue`] into one column,
//! [`FillsColumns`] from a query, and the kinds of columns that Postgres fills
//! itself.

use core::marker::PhantomData;

use crate::type_rules::{InScope, Param};
use crate::{Cell, Column, Expr, IntoValue, Sql, Table, Value, WholeRows};

/// Kind of a [`Column`] that an insert and an update can write. The default.
#[derive(Debug, Clone, Copy)]
pub struct Writable;

/// Kind of a [`Column`] that is [`Writable`], and that Postgres fills when an
/// insert leaves it out: from `#[column(default = ..)]`,
/// `#[column(generated_by_default_as_identity)]` or a serial in
/// `#[column(sql_type = "serial")]`.
#[derive(Debug, Clone, Copy)]
pub struct WritableWithDefault;

/// Kind of a [`Column`] that is `generated always as identity`, from
/// `#[column(generated_always_as_identity)]`. Only an insert can write it, after
/// [`overriding_system_value`](crate::InsertBuilder::overriding_system_value).
#[derive(Debug, Clone, Copy)]
pub struct GeneratedIdentity;

/// Kind of a [`Column`] that Postgres computes from other columns, from
/// `#[column(generated = ..)]`. No query can write it.
#[derive(Debug, Clone, Copy)]
pub struct GeneratedExpression;

/// The kind of a [`Column`] that `set` can write: [`Writable`] and
/// [`WritableWithDefault`]. Postgres rejects any value for a column that it
/// generates.
#[diagnostic::on_unimplemented(
    message = "`set` cannot write this column: Postgres generates its value (`{Self}`)",
    label = "this column is generated",
    note = "an insert can write a `generated always as identity` column: \
            `insert(table).overriding_system_value().columns((table.id,)).values((1,))`"
)]
pub trait Settable {}

impl Settable for Writable {}

impl Settable for WritableWithDefault {}

/// State of an [`InsertBuilder`](crate::InsertBuilder): Postgres fills the
/// `generated always as identity` columns. The default.
#[derive(Debug, Clone, Copy)]
pub struct SystemValue;

/// State of an [`InsertBuilder`](crate::InsertBuilder) after
/// [`overriding_system_value`](crate::InsertBuilder::overriding_system_value):
/// the insert fills the `generated always as identity` columns.
#[derive(Debug, Clone, Copy)]
pub struct OverridingSystemValue;

/// The kind of a [`Column`] that an insert in the state `O` can list in
/// [`columns`](crate::InsertBuilder::columns): [`Writable`],
/// [`WritableWithDefault`], and [`GeneratedIdentity`] when `O` is
/// [`OverridingSystemValue`].
#[diagnostic::on_unimplemented(
    message = "an insert cannot write this column: Postgres generates its value (`{Self}`)",
    label = "a column of this list is generated",
    note = "to write a `generated always as identity` column, call `.overriding_system_value()` before `.columns(..)`"
)]
pub trait Insertable<O> {
    /// Whether Postgres fills the column when an insert leaves it out.
    const HAS_DEFAULT: bool;
}

impl<O> Insertable<O> for Writable {
    const HAS_DEFAULT: bool = false;
}

impl<O> Insertable<O> for WritableWithDefault {
    const HAS_DEFAULT: bool = true;
}

impl Insertable<OverridingSystemValue> for GeneratedIdentity {
    const HAS_DEFAULT: bool = true;
}

/// Marker of [`ColumnValue`]: the value is a column of the table at position
/// `I` of the query, copied into the written column.
#[derive(Debug, Clone, Copy)]
pub struct Copied<I>(PhantomData<fn() -> I>);

/// A value written into a column that holds `V`, of a table whose columns are
/// in scope as `S`, as [`PartialRow::set`](crate::PartialRow::set) takes it: a
/// value of type `V` itself, a `&str` for a `String` column, or an
/// [`Expr<V, S>`](Expr) such as a [`sql!`](crate::sql!) over the table's columns
/// or [`excluded`](crate::excluded). These are the values that an
/// [`Operand`](crate::type_rules::Operand) takes, so writing a column is as
/// strict as comparing it. An empty expression writes `NULL`.
///
/// [`Update::set`](crate::Update::set) also takes a column of type `V`, or
/// one of type `V` for an `Option<V>` column. `I` is then [`Copied`], and
/// [`Param`] for every other value. `ColumnValue<V, S>` leaves columns out.
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::Cell;
/// use mizzle::type_rules::ColumnValue;
///
/// fn cell<V>(value: impl ColumnValue<V, ()>) -> Cell {
///     value.into_cell()
/// }
///
/// assert_eq!(cell::<i64>(7), Cell::Value(Value::I64(7)));
/// assert_eq!(cell::<String>("John"), Cell::Value(Value::Text("John".to_owned())));
/// assert!(matches!(cell::<String>(sql!("'John'")), Cell::Sql(_)));
/// ```
#[diagnostic::on_unimplemented(
    message = "a `{V}` column cannot be set to `{Self}`",
    label = "expected a `{V}` value or expression"
)]
pub trait ColumnValue<V, S, I = Param> {
    /// Converts the value into the cell written to the column.
    fn into_cell(self) -> Cell;
}

impl<V: IntoValue, S> ColumnValue<V, S> for V {
    fn into_cell(self) -> Cell {
        Cell::Value(self.into_value())
    }
}

// The only borrowed text, as for `Operand`: with an impl for `Option<&str>`,
// `set(users.note, None)` would not compile.
impl<S> ColumnValue<String, S> for &str {
    fn into_cell(self) -> Cell {
        Cell::Value(self.into_value())
    }
}

impl<V, S> ColumnValue<V, S> for Expr<V, S> {
    fn into_cell(self) -> Cell {
        match self.into_sql() {
            Some(sql) => Cell::Sql(sql),
            None => Cell::Value(Value::Null),
        }
    }
}

impl<T: Table + InScope<S, I>, V, K, S, I> ColumnValue<V, S, Copied<I>> for Column<T, V, K> {
    fn into_cell(self) -> Cell {
        column_cell(self)
    }
}

impl<T: Table + InScope<S, I>, V, K, S, I> ColumnValue<Option<V>, S, Copied<I>>
    for Column<T, V, K>
{
    fn into_cell(self) -> Cell {
        column_cell(self)
    }
}

fn column_cell<T: Table, V, K>(column: Column<T, V, K>) -> Cell {
    let mut sql = Sql::default();
    sql.push_column(column);
    Cell::Sql(sql)
}

/// The types of the columns that an insert lists, a tuple of 1 to 12 types.
/// [`WholeRows`] is not one, which tells the two forms of
/// [`InsertBuilder::values`](crate::InsertBuilder::values) apart.
pub trait ListedTypes {}

/// Rows of the type `Self`, which a query returns, fill the columns `C` of an
/// insert into table `T`, in
/// [`InsertBuilder::select`](crate::InsertBuilder::select).
///
/// `C` is [`WholeRows`] for every column of the table, which its struct fills
/// (see [`WholeRowOf`]), or the tuple of the listed columns' types. Then `Self`
/// is a tuple with one value for each, in the same order (see [`FillsColumn`]).
#[diagnostic::on_unimplemented(
    message = "the query returns `{Self}`, but the columns of the insert are `{C}`",
    label = "this query returns `{Self}`",
    note = "the query lists one value for each column of the insert, in the same order"
)]
pub trait FillsColumns<T, C> {}

impl<T: Table, Row: WholeRowOf<T::Row>> FillsColumns<T, WholeRows> for Row {}

/// The type `Self` is `Row`, the struct of the table that an insert without a
/// column list writes.
#[diagnostic::on_unimplemented(
    message = "the query returns `{Self}`, but the insert needs whole rows of its table, `{Row}`",
    label = "this query returns `{Self}`",
    note = "to fill the columns from another table, list them: `insert(table).columns((a, b)).select(query)`"
)]
pub trait WholeRowOf<Row> {}

impl<Row> WholeRowOf<Row> for Row {}

/// A value of the type `Self` fills a column of the type `V`: the same type, or
/// an `Option` of it.
#[diagnostic::on_unimplemented(
    message = "a query that returns `{Self}` cannot fill a `{V}` column",
    label = "a column of this query has the type `{Self}`, the column to fill `{V}`"
)]
pub trait FillsColumn<V> {}

impl<V> FillsColumn<V> for V {}

impl<V> FillsColumn<Option<V>> for V {}

// `FillsColumns` for tuples of 1 to 12 values. Each element is
// `Value Column`.
macro_rules! tuple_fills_columns {
    ($($value:ident $column:ident),+) => {
        impl<T, $($value, $column),+> FillsColumns<T, ($($column,)+)> for ($($value,)+)
        where
            $($value: FillsColumn<$column>,)+
        {
        }
    };
}

tuple_fills_columns!(V0 C0);
tuple_fills_columns!(V0 C0, V1 C1);
tuple_fills_columns!(V0 C0, V1 C1, V2 C2);
tuple_fills_columns!(V0 C0, V1 C1, V2 C2, V3 C3);
tuple_fills_columns!(V0 C0, V1 C1, V2 C2, V3 C3, V4 C4);
tuple_fills_columns!(V0 C0, V1 C1, V2 C2, V3 C3, V4 C4, V5 C5);
tuple_fills_columns!(V0 C0, V1 C1, V2 C2, V3 C3, V4 C4, V5 C5, V6 C6);
tuple_fills_columns!(V0 C0, V1 C1, V2 C2, V3 C3, V4 C4, V5 C5, V6 C6, V7 C7);
tuple_fills_columns!(V0 C0, V1 C1, V2 C2, V3 C3, V4 C4, V5 C5, V6 C6, V7 C7, V8 C8);
tuple_fills_columns!(V0 C0, V1 C1, V2 C2, V3 C3, V4 C4, V5 C5, V6 C6, V7 C7, V8 C8, V9 C9);
tuple_fills_columns!(
    V0 C0, V1 C1, V2 C2, V3 C3, V4 C4, V5 C5, V6 C6, V7 C7, V8 C8, V9 C9, V10 C10
);
tuple_fills_columns!(
    V0 C0, V1 C1, V2 C2, V3 C3, V4 C4, V5 C5, V6 C6, V7 C7, V8 C8, V9 C9, V10 C10, V11 C11
);
