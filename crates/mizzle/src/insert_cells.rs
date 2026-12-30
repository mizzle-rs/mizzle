//! [`InsertCells`]: what an insert writes, one cell per column, row after row.
//!
//! An insert owns its values, so it copies the texts of the table's structs. They
//! go into one buffer, because a `String` for each was the largest cost of
//! building an insert of many rows (decision #191).

use core::ops::Range;

use crate::{Cell, Value};

/// The cells of the rows of an insert, which [`ToRows`](crate::ToRows) and
/// [`ListedRows`](crate::ListedRows) fill.
///
/// ```
/// use mizzle::{Cell, InsertCells, Value};
///
/// let mut cells = InsertCells::default();
/// cells.push(Cell::Value(Value::I32(1)));
/// cells.push_text("John");
/// assert_eq!(cells.len(), 2);
/// ```
#[derive(Debug, Clone, Default)]
pub struct InsertCells {
    cells: Vec<StoredCell>,
    /// The texts of all `StoredCell::Text`, one after another.
    texts: String,
}

#[derive(Debug, Clone)]
enum StoredCell {
    Cell(Cell),
    /// Where the text is in `InsertCells::texts`.
    Text(Range<usize>),
}

/// A cell to render.
pub(crate) enum CellRef<'a> {
    Cell(&'a Cell),
    Text(&'a str),
}

impl InsertCells {
    /// Appends a cell.
    pub fn push(&mut self, cell: Cell) {
        self.cells.push(StoredCell::Cell(cell));
    }

    /// Appends a text. It means the same as a cell with a [`Value::Text`], but
    /// needs no `String` of its own.
    pub fn push_text(&mut self, text: &str) {
        let start = self.texts.len();
        self.texts.push_str(text);
        self.cells.push(StoredCell::Text(start..self.texts.len()));
    }

    /// The number of cells.
    #[must_use]
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    /// Whether there is no cell.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    pub(crate) fn reserve(&mut self, additional: usize) {
        self.cells.reserve(additional);
    }

    /// Makes every cell the default of its column.
    pub(crate) fn fill_with_defaults(&mut self) {
        self.cells.fill(StoredCell::Cell(Cell::Default));
    }

    /// Keeps the cells for which `keep` is true. It is called once for each, in
    /// order.
    pub(crate) fn retain(&mut self, mut keep: impl FnMut() -> bool) {
        self.cells.retain(|_| keep());
    }

    /// Whether a value comes from a subquery that got an empty condition.
    pub(crate) fn has_unfiltered_subquery(&self) -> bool {
        self.cells
            .iter()
            .any(|cell| matches!(cell, StoredCell::Cell(cell) if cell.has_unfiltered_subquery()))
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = CellRef<'_>> {
        self.cells.iter().map(|cell| match cell {
            StoredCell::Cell(cell) => CellRef::Cell(cell),
            StoredCell::Text(range) => CellRef::Text(&self.texts[range.clone()]),
        })
    }
}

// Compares what the cells mean, not whether a text is in the buffer.
impl PartialEq for InsertCells {
    fn eq(&self, other: &Self) -> bool {
        self.iter().eq(other.iter())
    }
}

impl PartialEq for CellRef<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Cell(a), Self::Cell(b)) => a == b,
            (Self::Text(a), Self::Text(b)) => a == b,
            (Self::Cell(cell), Self::Text(text)) | (Self::Text(text), Self::Cell(cell)) => {
                matches!(cell, Cell::Value(Value::Text(owned)) if owned == text)
            }
        }
    }
}
