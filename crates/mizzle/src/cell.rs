//! [`Cell`]: what an insert or an update writes into one column. [`RowCells`]:
//! the cells of one row.

use crate::{ColumnInfo, InsertCells, Sql, Value};

/// What an insert or update writes into one column.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
/// }
///
/// // A `Cell::Default` for the id, and a `Cell::Sql` for the name.
/// let john = PartialRow::new(users).set(users.name, sql!("upper({})", "john"));
/// let (sql, _) = insert(users).values(&john).to_sql();
/// assert_eq!(sql, r#"insert into "users" ("id", "name") values (default, upper($1))"#);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    /// The column's database default: `default`.
    Default,
    /// A value, sent as a `$n` parameter.
    Value(Value),
    /// A piece of SQL from [`sql!`](crate::sql!) or
    /// [`excluded`](crate::excluded), rendered in place.
    Sql(Sql),
}

impl Cell {
    /// Whether the value comes from a subquery that got an empty condition.
    pub(crate) fn has_unfiltered_subquery(&self) -> bool {
        matches!(self, Self::Sql(sql) if sql.has_unfiltered_subquery())
    }
}

/// The cells of one row without its table type: those of a
/// [`PartialRow`](crate::PartialRow), or the `set` list of an update or a
/// [`DoUpdate`](crate::DoUpdate). [`Cell::Default`] is a column that is not set.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RowCells {
    /// The columns of the table.
    columns: &'static [ColumnInfo],
    /// One cell per column, in column order.
    cells: Vec<Cell>,
}

impl RowCells {
    /// A row with no column set.
    pub(crate) fn new(columns: &'static [ColumnInfo]) -> Self {
        Self {
            columns,
            cells: vec![Cell::Default; columns.len()],
        }
    }

    /// Sets the cell of the column called `name`.
    pub(crate) fn set(&mut self, name: &str, value: Cell) {
        // A derived column is always found. Only a column made by hand with
        // `Column::new` and a name the table lacks is not, and is ignored.
        let index = self.columns.iter().position(|info| info.name == name);
        if let Some(cell) = index.and_then(|index| self.cells.get_mut(index)) {
            *cell = value;
        }
    }

    /// Appends what an insert writes. A column that is not set and has an insert
    /// function gets its value, as in Drizzle's `buildInsertQuery`
    /// (`drizzle-orm/src/pg-core/dialect.ts:690`).
    pub(crate) fn push_for_insert(&self, cells: &mut InsertCells) {
        for (column, cell) in self.columns.iter().zip(&self.cells) {
            cells.push(match (cell, column.insert_fn) {
                (Cell::Default, Some(insert_fn)) => insert_fn(),
                _ => cell.clone(),
            });
        }
    }

    /// Sets every column that is not set and has an update function, as
    /// Drizzle's `buildUpdateSet` does (`drizzle-orm/src/pg-core/dialect.ts:163`).
    pub(crate) fn fill_for_update(&mut self) {
        for (column, cell) in self.columns.iter().zip(&mut self.cells) {
            if matches!(cell, Cell::Default)
                && let Some(update_fn) = column.update_fn
            {
                *cell = update_fn();
            }
        }
    }

    /// Whether a set value comes from a subquery that got an empty condition.
    pub(crate) fn has_unfiltered_subquery(&self) -> bool {
        self.cells.iter().any(Cell::has_unfiltered_subquery)
    }

    /// The set columns as `(name, cell)` pairs in table column order, for a
    /// `set` list.
    pub(crate) fn assignments(&self) -> impl Iterator<Item = (&'static str, &Cell)> {
        self.columns
            .iter()
            .zip(&self.cells)
            .filter(|(_, cell)| !matches!(cell, Cell::Default))
            .map(|(column, cell)| (column.name, cell))
    }
}
