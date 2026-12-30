//! [`PartialRow`]: an insert row that sets some columns and leaves the rest
//! to the database or to the functions of the columns, as Drizzle does for the
//! keys an insert object omits.

use core::marker::PhantomData;

use crate::cell::RowCells;
use crate::type_rules::{ColumnValue, Settable};
use crate::{Column, InsertCells, Table, ToRows};

/// A row of table `T` that sets only some columns. Inserting it writes
/// `default` for every other column, so Postgres fills in serial ids,
/// column defaults or `NULL`. A column with a
/// [`default_fn`](derive@crate::Table#values-from-a-function) gets the value
/// of that function instead, a new one for each inserted row.
///
/// Use it where the table's struct cannot be built yet, such as a row whose
/// id the database generates. Insert it like the struct, alone or in a list.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
///     note: Option<String>,
/// }
///
/// let john = PartialRow::new(users).set(users.name, "John");
/// let (sql, params) = insert(users).values(&john).returning().to_sql();
/// assert_eq!(
///     sql,
///     r#"insert into "users" ("id", "name", "note") values (default, $1, default) returning "id", "name", "note""#
/// );
/// assert_eq!(params, [Value::Text("John".to_owned())]);
/// ```
#[derive(Debug, Clone)]
#[must_use = "a partial row does nothing until it is passed to `values`"]
pub struct PartialRow<T> {
    cells: RowCells,
    table: PhantomData<fn() -> T>,
}

impl<T: Table> PartialRow<T> {
    /// A row of `table` with no column set.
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
    /// let (sql, _) = insert(users).values(&PartialRow::new(users)).to_sql();
    /// assert_eq!(sql, r#"insert into "users" ("id") values (default)"#);
    /// ```
    pub fn new(_table: T) -> Self {
        Self::empty()
    }

    /// [`new`](Self::new) for callers that have the table type but not its
    /// value.
    pub(crate) fn empty() -> Self {
        Self {
            cells: RowCells::new(T::COLUMNS),
            table: PhantomData,
        }
    }

    /// Sets `column` to `value`, a value of the column's type (or a `&str`
    /// for a `String` column), or a [`sql!`](crate::sql!) expression
    /// rendered in place. Setting a column again replaces its value. Set an
    /// `Option` column to `None` to write `NULL` instead of the column's
    /// default, and any column to `sql!("default")` to skip its `default_fn`.
    ///
    /// A column that Postgres generates cannot be set. To write an identity
    /// column, list it after
    /// [`overriding_system_value`](crate::InsertBuilder::overriding_system_value).
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     name: String,
    ///     note: Option<String>,
    /// }
    ///
    /// let row = PartialRow::new(users)
    ///     .set(users.name, sql!("upper({})", "john"))
    ///     .set(users.note, None);
    /// let (sql, params) = insert(users).values(&row).to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"insert into "users" ("id", "name", "note") values (default, upper($1), $2)"#
    /// );
    /// assert_eq!(params, [Value::Text("john".to_owned()), Value::Null]);
    /// ```
    pub fn set<V, K: Settable>(
        mut self,
        column: Column<T, V, K>,
        value: impl ColumnValue<V, T>,
    ) -> Self {
        self.cells.set(column.name(), value.into_cell());
        self
    }

    pub(crate) fn into_cells(self) -> RowCells {
        self.cells
    }
}

impl<T: Table> ToRows<T> for PartialRow<T> {
    fn push_cells(&self, cells: &mut InsertCells) {
        self.cells.push_for_insert(cells);
    }
}
