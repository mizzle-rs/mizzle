//! [`PgRow`]: a tokio-postgres row, read by mizzle's `FromRow`.

use std::error::Error;

use mizzle::{
    ArrayRef, DatabaseRow, FromValueError, Interval, Line, Point, ReadElement, RecordRef, TimeTz,
    ValueRef,
};
use tokio_postgres::types::{FromSql, Kind, Type};
use tokio_postgres::{Column, Row};

use crate::params::{JSONB_VERSION, base_type};

/// Reads the columns of a tokio-postgres row as [`ValueRef`]s.
pub(crate) struct PgRow<'a> {
    pub(crate) row: &'a Row,
    /// The [`column_readers`] of the row's columns.
    pub(crate) readers: &'a [Result<ColumnReader, FromValueError>],
}

/// How to read the values of one result column.
pub(crate) struct ColumnReader {
    /// Reads a value, or one element when the column is an array.
    read_value: ReadElement,
    is_array: bool,
}

impl ColumnReader {
    // Runs for every value.
    #[inline]
    fn read<'a>(&self, raw: &'a [u8]) -> Result<ValueRef<'a>, FromValueError> {
        if self.is_array {
            ArrayRef::from_binary(raw, self.read_value).map(ValueRef::Array)
        } else {
            (self.read_value)(raw)
        }
    }
}

/// The reader of each column, chosen from its Postgres type, or the error for
/// a type that the driver cannot read yet. Call it once per query: choosing
/// again for every value is slow.
pub(crate) fn column_readers(columns: &[Column]) -> Vec<Result<ColumnReader, FromValueError>> {
    columns
        .iter()
        .map(|column| column_reader(column.type_()))
        .collect()
}

fn column_reader(ty: &Type) -> Result<ColumnReader, FromValueError> {
    let (value_type, is_array) = match ty.kind() {
        // Postgres reports a domain column as its base type, but not the
        // elements of an array.
        Kind::Array(element_type) => (base_type(element_type), true),
        // tokio-postgres does not count `record[]` as an array.
        _ if *ty == Type::RECORD_ARRAY => (&Type::RECORD, true),
        _ => (ty, false),
    };
    match reader(value_type) {
        Some(read_value) => Ok(ColumnReader {
            read_value,
            is_array,
        }),
        None => Err(FromValueError::UnsupportedType(ty.name().to_owned())),
    }
}

impl DatabaseRow for PgRow<'_> {
    // Runs for every value, and the caller is in another crate.
    #[inline]
    fn value(&self, index: usize) -> Result<ValueRef<'_>, FromValueError> {
        let column = match self.readers.get(index) {
            Some(Ok(column)) => column,
            Some(Err(unsupported)) => return Err(unsupported.clone()),
            None => {
                return Err(FromValueError::Invalid(format!(
                    "the row has no column {index}"
                )));
            }
        };
        match self.row.try_get::<_, Option<RawValue<'_>>>(index) {
            Ok(Some(RawValue(raw))) => column.read(raw),
            Ok(None) => Ok(ValueRef::Null),
            Err(error) => Err(FromValueError::Invalid(error.to_string())),
        }
    }

    fn column_name(&self, index: usize) -> &str {
        self.row
            .columns()
            .get(index)
            .map_or("", |column| column.name())
    }
}

/// The bytes of a column in Postgres's binary form, of any type.
struct RawValue<'a>(&'a [u8]);

impl<'a> FromSql<'a> for RawValue<'a> {
    fn from_sql(_ty: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn Error + Sync + Send>> {
        Ok(RawValue(raw))
    }

    // Any type: `reader` picks the decoding.
    fn accepts(_ty: &Type) -> bool {
        true
    }
}

/// Reads one field of a record. Postgres sends the type of a field as its id, in
/// every row, so the reader is chosen for every value. This costs about 1% of a
/// query (decision #172).
fn read_field(type_id: u32, raw: Option<&[u8]>) -> Result<ValueRef<'_>, FromValueError> {
    // Only the built-in types have a fixed id.
    let ty = Type::from_oid(type_id).ok_or(FromValueError::UnknownType(type_id))?;
    let field = column_reader(&ty)?;
    raw.map_or(Ok(ValueRef::Null), |raw| field.read(raw))
}

/// The function that reads a value of Postgres type `ty` from its binary
/// form, or `None` when the driver cannot read the type yet. It reads a
/// column of that type and each element of an array of it.
/// tokio-postgres's own `FromSql` impls for time, uuid and JSON types need
/// other crates (decision #32), so every type is read here the same way.
fn reader(ty: &Type) -> Option<ReadElement> {
    if let Kind::Enum(_) = ty.kind() {
        // A binary enum is its label, read as text (decision #10).
        return Some(|raw| utf8(raw).map(ValueRef::Text));
    }
    let read: ReadElement = match *ty {
        Type::BOOL => |raw| fixed::<1>(raw).map(|[byte]| ValueRef::Bool(byte != 0)),
        Type::INT2 => |raw| fixed(raw).map(|bytes| ValueRef::I16(i16::from_be_bytes(bytes))),
        Type::INT4 => |raw| fixed(raw).map(|bytes| ValueRef::I32(i32::from_be_bytes(bytes))),
        Type::INT8 => |raw| fixed(raw).map(|bytes| ValueRef::I64(i64::from_be_bytes(bytes))),
        Type::FLOAT4 => |raw| fixed(raw).map(|bytes| ValueRef::F32(f32::from_be_bytes(bytes))),
        Type::FLOAT8 => |raw| fixed(raw).map(|bytes| ValueRef::F64(f64::from_be_bytes(bytes))),
        // A literal in a record keeps the type `unknown`, as in `row('post')`. In
        // the list of a plain select Postgres makes it a `text`.
        Type::TEXT | Type::VARCHAR | Type::BPCHAR | Type::NAME | Type::UNKNOWN => {
            |raw| utf8(raw).map(ValueRef::Text)
        }
        Type::TIMESTAMPTZ => {
            |raw| fixed(raw).map(|bytes| ValueRef::TimestampTz(i64::from_be_bytes(bytes)))
        }
        Type::TIMESTAMP => {
            |raw| fixed(raw).map(|bytes| ValueRef::Timestamp(i64::from_be_bytes(bytes)))
        }
        Type::DATE => |raw| fixed(raw).map(|bytes| ValueRef::Date(i32::from_be_bytes(bytes))),
        Type::TIME => |raw| fixed(raw).map(|bytes| ValueRef::Time(i64::from_be_bytes(bytes))),
        Type::TIMETZ => |raw| fixed(raw).map(|bytes| ValueRef::TimeTz(time_tz(bytes))),
        Type::INTERVAL => |raw| fixed(raw).map(|bytes| ValueRef::Interval(interval(bytes))),
        Type::UUID => |raw| fixed(raw).map(ValueRef::Uuid),
        Type::JSON => |raw| utf8(raw).map(ValueRef::Json),
        Type::JSONB => |raw| jsonb_text(raw).map(ValueRef::Json),
        Type::NUMERIC => |raw| Ok(ValueRef::Numeric(raw)),
        Type::BYTEA => |raw| Ok(ValueRef::Bytes(raw)),
        Type::POINT => |raw| floats(raw).map(|[x, y]| ValueRef::Point(Point { x, y })),
        Type::LINE => |raw| floats(raw).map(|[a, b, c]| ValueRef::Line(Line { a, b, c })),
        Type::RECORD => |raw| RecordRef::from_binary(raw, read_field).map(ValueRef::Record),
        _ => return None,
    };
    Some(read)
}

/// The bytes of a fixed-size value.
fn fixed<const N: usize>(raw: &[u8]) -> Result<[u8; N], FromValueError> {
    raw.try_into()
        .map_err(|_| FromValueError::Invalid(format!("expected {N} bytes, found {}", raw.len())))
}

/// The numbers of a `point` or a `line`, as `params.rs` writes them.
fn floats<const N: usize>(raw: &[u8]) -> Result<[f64; N], FromValueError> {
    let (numbers, rest) = raw.as_chunks::<8>();
    match <[[u8; 8]; N]>::try_from(numbers) {
        Ok(numbers) if rest.is_empty() => Ok(numbers.map(f64::from_be_bytes)),
        _ => Err(FromValueError::Invalid(format!(
            "expected {} bytes, found {}",
            N * 8,
            raw.len()
        ))),
    }
}

fn utf8(raw: &[u8]) -> Result<&str, FromValueError> {
    std::str::from_utf8(raw).map_err(|error| FromValueError::Invalid(error.to_string()))
}

/// The text of a `jsonb` value, after its format version byte.
fn jsonb_text(raw: &[u8]) -> Result<&str, FromValueError> {
    match raw.split_first() {
        Some((&JSONB_VERSION, text)) => utf8(text),
        _ => Err(FromValueError::Invalid(
            "unsupported binary jsonb format version".to_owned(),
        )),
    }
}

/// Microseconds, then the offset with the opposite sign, as `params.rs` writes
/// them.
fn time_tz(bytes: [u8; 12]) -> TimeTz {
    let [microseconds @ .., z0, z1, z2, z3] = bytes;
    TimeTz {
        microseconds: i64::from_be_bytes(microseconds),
        offset_seconds: i32::from_be_bytes([z0, z1, z2, z3]).wrapping_neg(),
    }
}

/// Microseconds, days, months, as `params.rs` writes them.
fn interval(bytes: [u8; 16]) -> Interval {
    let [microseconds @ .., d0, d1, d2, d3, m0, m1, m2, m3] = bytes;
    Interval {
        microseconds: i64::from_be_bytes(microseconds),
        days: i32::from_be_bytes([d0, d1, d2, d3]),
        months: i32::from_be_bytes([m0, m1, m2, m3]),
    }
}
