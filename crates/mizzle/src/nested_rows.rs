//! Rows inside a value: a [`NestedRows<R>`] reads a list of rows from one
//! column, as `array_agg(row(..))` returns it.
//!
//! The driver hands over the column as an [`ArrayRef`](crate::ArrayRef) whose
//! elements are [`RecordRef`]s, views of Postgres's binary `record`. That form is
//! the number of fields, then for each field the id of its type, its length (-1
//! for `NULL`) and its bytes. It has no names, so a row reads its fields by
//! position, through the same [`FromRow`] as a row of the result.

use std::cell::Cell;
use std::fmt;

use crate::binary_form::{malformed, take_i32, take_type_id, take_value};
use crate::{DatabaseRow, DecodeError, FromRow, FromValue, FromValueError, ValueRef};

/// Reads one field of a record from the id of its Postgres type and its binary
/// form, `None` for `NULL`, as a driver does for a column of that type.
///
/// It returns [`FromValueError::UnknownType`] for an id that it does not know,
/// also for `NULL`, so that such a query fails before the first row with a value.
pub type ReadField =
    for<'b> fn(type_id: u32, raw: Option<&'b [u8]>) -> Result<ValueRef<'b>, FromValueError>;

/// One row inside a value, Postgres's `record`, borrowed from the driver's row in
/// binary form.
///
/// A driver builds it with [`from_binary`](RecordRef::from_binary), and
/// [`decode`](RecordRef::decode) reads it into a struct or a tuple.
///
/// ```
/// use mizzle::{FromValueError, RecordRef, ValueRef};
///
/// fn read_field(type_id: u32, raw: Option<&[u8]>) -> Result<ValueRef<'_>, FromValueError> {
///     match (type_id, raw) {
///         (23, None) => Ok(ValueRef::Null),
///         (23, Some(&[a, b, c, d])) => Ok(ValueRef::I32(i32::from_be_bytes([a, b, c, d]))),
///         _ => Err(FromValueError::UnknownType(type_id)),
///     }
/// }
///
/// // `row(7, null::integer)`: two fields, each with the type `int4` (id 23), then
/// // 4 bytes holding 7, and NULL.
/// let raw = [2, 23, 4, 7, 23, -1_i32].map(i32::to_be_bytes).concat();
///
/// let record = RecordRef::from_binary(&raw, read_field)?;
/// assert_eq!(record.decode::<(i32, Option<i32>)>(), Ok((7, None)));
/// # Ok::<(), FromValueError>(())
/// ```
#[derive(Clone, Copy)]
pub struct RecordRef<'a> {
    field_count: usize,
    /// The fields in order, each a type id, a length and its bytes.
    fields: &'a [u8],
    read_field: ReadField,
}

impl<'a> RecordRef<'a> {
    /// Reads the number of fields of a record in Postgres's binary form. Each
    /// field is read later, with `read_field`.
    ///
    /// # Errors
    ///
    /// [`FromValueError::Invalid`] when the number is cut short or negative.
    pub fn from_binary(raw: &'a [u8], read_field: ReadField) -> Result<Self, FromValueError> {
        let mut fields = raw;
        let field_count = usize::try_from(take_i32(&mut fields)?)
            .map_err(|_| malformed("its field count is negative"))?;
        Ok(RecordRef {
            field_count,
            fields,
            read_field,
        })
    }

    /// Decodes the record as if its fields were the columns of a result row, by
    /// position. Further fields are ignored.
    ///
    /// # Errors
    ///
    /// When a field is missing or does not decode.
    pub fn decode<R: FromRow>(&self) -> Result<R, DecodeError> {
        R::from_row(&RecordRow {
            record: *self,
            next_field: Cell::new((0, self.fields)),
        })
    }
}

impl fmt::Debug for RecordRef<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RecordRef")
            .field("field_count", &self.field_count)
            .field("fields", &self.fields)
            .finish_non_exhaustive()
    }
}

// Compares the bytes only: function pointers have no reliable equality.
impl PartialEq for RecordRef<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.field_count == other.field_count && self.fields == other.fields
    }
}

/// Postgres's names for the first fields of a `row(..)`, for the errors of a tuple.
/// A struct names its columns itself.
const FIELD_NAMES: [&str; 16] = [
    "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12", "f13", "f14", "f15",
    "f16",
];

/// A [`RecordRef`] while it is decoded.
struct RecordRow<'a> {
    record: RecordRef<'a>,
    /// The index of the field after the last one read, and the bytes from there.
    /// Only the bytes before a field say where it starts, and `FromRow` reads the
    /// fields in order, so each read continues here.
    next_field: Cell<(usize, &'a [u8])>,
}

impl DatabaseRow for RecordRow<'_> {
    fn value(&self, index: usize) -> Result<ValueRef<'_>, FromValueError> {
        if index >= self.record.field_count {
            return Err(FromValueError::Invalid(format!(
                "the record has too few fields: {}",
                self.record.field_count
            )));
        }
        let (mut next, mut fields) = self.next_field.get();
        if index < next {
            (next, fields) = (0, self.record.fields);
        }
        for _ in next..index {
            take_field(&mut fields)?;
        }
        let (type_id, raw) = take_field(&mut fields)?;
        self.next_field.set((index + 1, fields));
        (self.record.read_field)(type_id, raw)
    }

    fn column_name(&self, index: usize) -> &str {
        match FIELD_NAMES.get(index) {
            Some(name) => name,
            // A tuple has at most 16 fields, but one of them can be a whole table.
            None if index < self.record.field_count => "f17 or later",
            None => "",
        }
    }
}

/// Takes one field off the front of `fields`: the id of its type, and its bytes
/// or `None` for `NULL`.
fn take_field<'a>(fields: &mut &'a [u8]) -> Result<(u32, Option<&'a [u8]>), FromValueError> {
    Ok((take_type_id(fields)?, take_value(fields)?))
}

/// A list of rows from one column of type `record[]`, such as the lines of each
/// order. `R` is a struct with `#[derive(Table)]` or a tuple.
///
/// [`with_many`](crate::Select::with_many) writes such a list and reads it into a
/// `Vec`. This type is for a query written by hand.
///
/// ```no_run
/// use mizzle::NestedRows;
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "lines")]
/// struct Line {
///     id: i64,
///     product: String,
/// }
///
/// async fn orders_with_lines<D: Session>(db: &D) -> Result<Vec<(i64, NestedRows<Line>)>, D::Error> {
///     db.execute(sql!(
///         "select id, (
///             select coalesce(array_agg(row(lines.id, lines.product) order by lines.id), '{{}}')
///             from lines where lines.order_id = orders.id
///         ) from orders"
///     ))
///     .rows()
///     .await
/// }
/// ```
///
/// The fields are read by position, also for a struct, because a `record` has no
/// names: list them in the order of the struct. `coalesce` gives an order without
/// lines an empty list. Without it the value is `NULL`, which reads into an
/// `Option<NestedRows<Line>>`.
///
/// Postgres sends only the id of each field's type, and the driver knows the ids of
/// the built-in types. A field of an enum, a domain, or an array of one is
/// [`FromValueError::UnknownType`]. Cast it to the type under it, such as
/// `status::text` or `statuses::text[]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NestedRows<R>(pub Vec<R>);

impl<R: FromRow> FromValue for NestedRows<R> {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        let ValueRef::Array(records) = value else {
            return Err(FromValueError::wrong_type("array", value));
        };
        let rows: Result<Vec<R>, FromValueError> = records.elements().map(decode_element).collect();
        rows.map(NestedRows)
    }
}

fn decode_element<R: FromRow>(
    element: Result<ValueRef<'_>, FromValueError>,
) -> Result<R, FromValueError> {
    match element? {
        ValueRef::Record(record) => record
            .decode()
            .map_err(|error| FromValueError::Row(Box::new(error))),
        other => Err(FromValueError::wrong_type("record", other)),
    }
}
