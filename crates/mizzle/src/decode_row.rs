//! Decoding rows: [`DatabaseRow`] is a result row as a driver returns it, and
//! [`FromRow`] builds a struct or a tuple from one, by column index. Each column
//! goes through [`FromValue`], which is in `value_ref.rs`.

use thiserror::Error;

use crate::{FromValue, FromValueError, ValueRef};

/// A result row as a driver returns it, read column by column.
///
/// Drivers implement this for their row type. Columns are counted from 0 in
/// select-list order.
///
/// ```
/// use mizzle::{DatabaseRow, FromValueError, ValueRef};
///
/// /// A row held in memory.
/// struct ValuesRow(Vec<ValueRef<'static>>);
///
/// impl DatabaseRow for ValuesRow {
///     fn value(&self, index: usize) -> Result<ValueRef<'_>, FromValueError> {
///         self.0
///             .get(index)
///             .copied()
///             .ok_or_else(|| FromValueError::Invalid(format!("no column {index}")))
///     }
/// }
///
/// let row = ValuesRow(vec![ValueRef::I64(7), ValueRef::Null]);
/// assert_eq!(row.decode::<i64>(0, "id"), Ok(7));
/// assert_eq!(row.decode::<Option<String>>(1, "note"), Ok(None));
/// ```
pub trait DatabaseRow {
    /// The value of the column at `index`.
    ///
    /// # Errors
    ///
    /// When the row has no such column, or the driver cannot read the
    /// column's Postgres type.
    fn value(&self, index: usize) -> Result<ValueRef<'_>, FromValueError>;

    /// The name of the column at `index` as the database reports it. A
    /// tuple decoded from the row uses it to name a column in a
    /// [`DecodeError`], and a struct read by [`Execute::rows`](crate::Execute::rows)
    /// finds its columns by it. Empty after the last column, and when the
    /// driver does not know the name.
    fn column_name(&self, _index: usize) -> &str {
        ""
    }

    /// Decodes the column at `index` into `V`. `column` names the column in
    /// the error.
    ///
    /// # Errors
    ///
    /// When [`value`](DatabaseRow::value) or [`FromValue::from_value`] fails.
    fn decode<V: FromValue>(&self, index: usize, column: &str) -> Result<V, DecodeError> {
        self.value(index)
            .and_then(V::from_value)
            .map_err(|reason| DecodeError::new(column, reason))
    }
}

/// A Rust type built from a whole result row.
///
/// `#[derive(Table)]` implements it for the struct: field `i` reads column
/// `i`, which matches the select list of `select(()).from(table)`. Tuples of
/// 1 to 16 [`FromValue`] types implement it the same way, element `i` from
/// column `i`: they are the rows of a column list such as
/// `returning_columns((users.id, users.name))`.
///
/// ```
/// use mizzle::{DatabaseRow, FromRow, FromValueError, Table, ValueRef};
///
/// #[derive(Debug, PartialEq, Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
/// }
///
/// struct ValuesRow(Vec<ValueRef<'static>>);
///
/// impl DatabaseRow for ValuesRow {
///     fn value(&self, index: usize) -> Result<ValueRef<'_>, FromValueError> {
///         self.0
///             .get(index)
///             .copied()
///             .ok_or_else(|| FromValueError::Invalid(format!("no column {index}")))
///     }
/// }
///
/// let row = ValuesRow(vec![ValueRef::I32(1), ValueRef::Text("John")]);
/// assert_eq!(User::from_row(&row), Ok(User { id: 1, name: "John".to_owned() }));
/// assert_eq!(<(i32, String)>::from_row(&row), Ok((1, "John".to_owned())));
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be read from a row",
    label = "expected a tuple of values or a struct with `#[derive(Table)]`",
    note = "for a single column, write a tuple of one value: `({Self},)`"
)]
pub trait FromRow: Sized {
    /// The names of the columns that `from_row` reads, in order, or empty when
    /// `Self` has no names for them, as a tuple.
    /// [`Execute::rows`](crate::Execute::rows) uses them to find the columns
    /// of a query written by hand.
    const COLUMN_NAMES: &'static [&'static str] = &[];

    /// How many columns `from_row` reads, or 0 when `Self` does not say. A driver
    /// refuses a query that returns fewer, before it runs
    /// ([`QueryError::TooFewColumns`](crate::QueryError::TooFewColumns)).
    const COLUMN_COUNT: usize = Self::COLUMN_NAMES.len();

    /// Builds `Self` from `row`.
    ///
    /// # Errors
    ///
    /// When a column does not decode into its field.
    fn from_row(row: &impl DatabaseRow) -> Result<Self, DecodeError>;

    /// Finds the columns that `from_row` reads by name, for
    /// [`from_row_at`](Self::from_row_at). `names` are the columns that the query
    /// returns. The result is empty when `Self` reads its columns by position, as
    /// all types do except the rows of [`Execute::rows`](crate::Execute::rows).
    ///
    /// A driver calls it once per query, because searching the names again for
    /// every row is slow. When it knows the names before the query runs, it calls
    /// it then: a write that lacks a column changes nothing.
    ///
    /// ```
    /// use mizzle::{DatabaseRow, DecodeError, FromRow};
    ///
    /// /// What a driver does with the rows of one query.
    /// fn decode_rows<R: FromRow>(
    ///     names: &[&str],
    ///     rows: &[impl DatabaseRow],
    /// ) -> Result<Vec<R>, DecodeError> {
    ///     let positions = R::find_columns(names.iter().copied())?;
    ///     rows.iter().map(|row| R::from_row_at(row, &positions)).collect()
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// When no column has a name that `Self` needs, or several have it.
    fn find_columns<'a>(
        _names: impl Iterator<Item = &'a str> + Clone,
    ) -> Result<Vec<usize>, DecodeError> {
        Ok(Vec::new())
    }

    /// Builds `Self` from `row`, as [`from_row`](Self::from_row) does, with the
    /// `positions` that [`find_columns`](Self::find_columns) found for the query.
    ///
    /// # Errors
    ///
    /// When a column does not decode into its field.
    fn from_row_at(row: &impl DatabaseRow, _positions: &[usize]) -> Result<Self, DecodeError> {
        Self::from_row(row)
    }
}

// `FromRow` for tuples of 1 to 16 values, element `i` from column `i`.
macro_rules! tuple_from_row {
    ($($value:ident $index:tt),+) => {
        impl<$($value: FromValue),+> FromRow for ($($value,)+) {
            const COLUMN_COUNT: usize = [$($index),+].len();

            fn from_row(row: &impl DatabaseRow) -> Result<Self, DecodeError> {
                Ok(($(row.decode::<$value>($index, row.column_name($index))?,)+))
            }
        }
    };
}

tuple_from_row!(A 0);
tuple_from_row!(A 0, B 1);
tuple_from_row!(A 0, B 1, C 2);
tuple_from_row!(A 0, B 1, C 2, D 3);
tuple_from_row!(A 0, B 1, C 2, D 3, E 4);
tuple_from_row!(A 0, B 1, C 2, D 3, E 4, F 5);
tuple_from_row!(A 0, B 1, C 2, D 3, E 4, F 5, G 6);
tuple_from_row!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7);
tuple_from_row!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8);
tuple_from_row!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9);
tuple_from_row!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10);
tuple_from_row!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11);
tuple_from_row!(
    A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11,
    M 12
);
tuple_from_row!(
    A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11,
    M 12, N 13
);
tuple_from_row!(
    A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11,
    M 12, N 13, O 14
);
tuple_from_row!(
    A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11,
    M 12, N 13, O 14, P 15
);

/// A column of a result row that did not decode into its Rust field.
///
/// ```
/// use mizzle::{DatabaseRow, FromValueError, ValueRef};
///
/// struct ValuesRow(Vec<ValueRef<'static>>);
///
/// impl DatabaseRow for ValuesRow {
///     fn value(&self, index: usize) -> Result<ValueRef<'_>, FromValueError> {
///         self.0
///             .get(index)
///             .copied()
///             .ok_or_else(|| FromValueError::Invalid(format!("no column {index}")))
///     }
/// }
///
/// let row = ValuesRow(vec![ValueRef::Null]);
/// let error = row.decode::<i64>(0, "id").unwrap_err();
/// assert_eq!(error.column(), "id");
/// assert_eq!(error.reason(), &FromValueError::UnexpectedNull);
/// assert_eq!(
///     error.to_string(),
///     "cannot decode column `id`: unexpected NULL, decode a nullable column into `Option<_>`"
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("cannot decode column `{column}`: {reason}")]
pub struct DecodeError {
    column: String,
    reason: FromValueError,
}

impl DecodeError {
    pub(crate) fn new(column: &str, reason: FromValueError) -> Self {
        Self {
            column: column.to_owned(),
            reason,
        }
    }

    /// The SQL name of the column.
    ///
    /// ```
    /// # use mizzle::{DatabaseRow, FromValueError, ValueRef};
    /// # struct OneNull;
    /// # impl DatabaseRow for OneNull {
    /// #     fn value(&self, _: usize) -> Result<ValueRef<'_>, FromValueError> {
    /// #         Ok(ValueRef::Null)
    /// #     }
    /// # }
    /// let error = OneNull.decode::<i64>(0, "id").unwrap_err();
    /// assert_eq!(error.column(), "id");
    /// ```
    #[must_use]
    pub fn column(&self) -> &str {
        &self.column
    }

    /// Why the column did not decode.
    ///
    /// ```
    /// # use mizzle::{DatabaseRow, FromValueError, ValueRef};
    /// # struct OneNull;
    /// # impl DatabaseRow for OneNull {
    /// #     fn value(&self, _: usize) -> Result<ValueRef<'_>, FromValueError> {
    /// #         Ok(ValueRef::Null)
    /// #     }
    /// # }
    /// let error = OneNull.decode::<i64>(0, "id").unwrap_err();
    /// assert_eq!(error.reason(), &FromValueError::UnexpectedNull);
    /// ```
    #[must_use]
    pub fn reason(&self) -> &FromValueError {
        &self.reason
    }
}
