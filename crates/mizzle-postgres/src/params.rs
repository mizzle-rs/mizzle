//! [`PgParam`]: a mizzle [`ParamRef`] as a tokio-postgres query parameter.

use std::error::Error;
use std::fmt;

use bytes::{BufMut, BytesMut};
use mizzle::{Interval, Line, ParamRef, Point, TimeTz, Value};
use tokio_postgres::types::{IsNull, Kind, ToSql, Type, to_sql_checked};

/// Binds a parameter in Postgres's binary format through the matching Rust
/// type's `ToSql`, which checks that the Postgres type fits.
pub(crate) struct PgParam<'a>(pub(crate) ParamRef<'a>);

/// Without the value, which can be a secret: tokio-postgres logs each parameter at the level
/// `debug`.
impl fmt::Debug for PgParam<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("..")
    }
}

impl ToSql for PgParam<'_> {
    fn to_sql(
        &self,
        ty: &Type,
        out: &mut BytesMut,
    ) -> Result<IsNull, Box<dyn Error + Sync + Send>> {
        let ty = base_type(ty);
        let value = match self.0 {
            ParamRef::Text(text) => return put_text(ty, out, text),
            ParamRef::Value(value) => value,
            // Only a newer version of the core has more kinds of parameters.
            _ => return Err("this version of mizzle-postgres cannot send the parameter".into()),
        };
        match value {
            Value::Null => Ok(IsNull::Yes),
            Value::Bool(value) => value.to_sql_checked(ty, out),
            Value::I16(value) => value.to_sql_checked(ty, out),
            Value::I32(value) => value.to_sql_checked(ty, out),
            Value::I64(value) => value.to_sql_checked(ty, out),
            Value::F32(value) => value.to_sql_checked(ty, out),
            Value::F64(value) => value.to_sql_checked(ty, out),
            Value::Text(text) => put_text(ty, out, text),
            Value::TimestampTz(micros) => {
                put_checked(ty, &Type::TIMESTAMPTZ, out, &micros.to_be_bytes())
            }
            Value::Timestamp(micros) => {
                put_checked(ty, &Type::TIMESTAMP, out, &micros.to_be_bytes())
            }
            Value::Date(days) => put_checked(ty, &Type::DATE, out, &days.to_be_bytes()),
            Value::Time(micros) => put_checked(ty, &Type::TIME, out, &micros.to_be_bytes()),
            Value::TimeTz(time) => put_checked(ty, &Type::TIMETZ, out, &time_tz_to_binary(*time)),
            Value::Interval(interval) => {
                put_checked(ty, &Type::INTERVAL, out, &interval_to_binary(*interval))
            }
            Value::Uuid(bytes) => put_checked(ty, &Type::UUID, out, bytes),
            Value::Json(text) => put_json(ty, out, text),
            Value::Numeric(numeric) => put_checked(ty, &Type::NUMERIC, out, &numeric.to_binary()),
            Value::Bytes(bytes) => bytes.to_sql_checked(ty, out),
            Value::Point(Point { x, y }) => {
                put_checked(ty, &Type::POINT, out, &floats_to_binary(&[*x, *y]))
            }
            Value::Line(Line { a, b, c }) => {
                put_checked(ty, &Type::LINE, out, &floats_to_binary(&[*a, *b, *c]))
            }
            Value::Array(elements) => put_array(ty, out, elements),
            // The query builders refuse this before it gets here.
            Value::Placeholder(placeholder) => {
                Err(format!("no value for the placeholder `{}`", placeholder.name()).into())
            }
            _ => Err("this version of mizzle-postgres cannot send the value".into()),
        }
    }

    // Any type: `to_sql` checks it against the variant.
    fn accepts(_ty: &Type) -> bool {
        true
    }

    to_sql_checked!();
}

/// The type that says how the values of `ty` look in binary form: for a domain,
/// which adds a check to another type, that other type, and else `ty` itself.
pub(crate) fn base_type(ty: &Type) -> &Type {
    // `kind` is slow for a call per parameter, so the most common types skip it.
    if matches!(
        *ty,
        Type::BOOL
            | Type::INT4
            | Type::INT8
            | Type::TEXT
            | Type::VARCHAR
            | Type::TIMESTAMPTZ
            | Type::UUID
    ) {
        return ty;
    }
    match ty.kind() {
        Kind::Domain(inner) => base_type(inner),
        _ => ty,
    }
}

/// Writes a text, or the label of an enum.
fn put_text(
    ty: &Type,
    out: &mut BytesMut,
    text: &str,
) -> Result<IsNull, Box<dyn Error + Sync + Send>> {
    // A binary enum is its label. Postgres rejects unknown labels. The two text
    // types come first, because `kind` is slow (see `base_type`).
    if matches!(*ty, Type::TEXT | Type::VARCHAR) || matches!(ty.kind(), Kind::Enum(_)) {
        out.extend_from_slice(text.as_bytes());
        return Ok(IsNull::No);
    }
    text.to_sql_checked(ty, out)
}

/// Writes `bytes`, a value already in Postgres's binary form, after checking
/// that the parameter has the value's type `expected`. tokio-postgres's own
/// `ToSql` impls for time, uuid and numeric types need another crate
/// (decision #32).
fn put_checked(
    ty: &Type,
    expected: &Type,
    out: &mut BytesMut,
    bytes: &[u8],
) -> Result<IsNull, Box<dyn Error + Sync + Send>> {
    if ty != expected {
        return Err(format!(
            "cannot bind a `{}` value to a parameter of Postgres type `{}`",
            expected.name(),
            ty.name()
        )
        .into());
    }
    out.extend_from_slice(bytes);
    Ok(IsNull::No)
}

/// Postgres's binary `timetz`: microseconds, then the offset in seconds behind
/// UTC, the opposite sign of what it prints. Big-endian.
fn time_tz_to_binary(time: TimeTz) -> [u8; 12] {
    // Wrapping changes only `i32::MIN`, which Postgres refuses either way.
    let seconds_behind_utc = time.offset_seconds.wrapping_neg();
    let mut bytes = [0; 12];
    bytes[..8].copy_from_slice(&time.microseconds.to_be_bytes());
    bytes[8..].copy_from_slice(&seconds_behind_utc.to_be_bytes());
    bytes
}

/// Postgres's binary `interval`: microseconds, days, months, big-endian.
fn interval_to_binary(interval: Interval) -> [u8; 16] {
    let mut bytes = [0; 16];
    bytes[..8].copy_from_slice(&interval.microseconds.to_be_bytes());
    bytes[8..12].copy_from_slice(&interval.days.to_be_bytes());
    bytes[12..].copy_from_slice(&interval.months.to_be_bytes());
    bytes
}

/// Postgres's binary `point` and `line`: their numbers in order, big-endian.
fn floats_to_binary(numbers: &[f64]) -> Vec<u8> {
    numbers
        .iter()
        .flat_map(|number| number.to_be_bytes())
        .collect()
}

/// Writes JSON text for a `json` parameter, or for a `jsonb` one after the
/// format version byte `1` that binary `jsonb` starts with. tokio-postgres's
/// own `ToSql` for JSON needs serde_json.
fn put_json(
    ty: &Type,
    out: &mut BytesMut,
    text: &str,
) -> Result<IsNull, Box<dyn Error + Sync + Send>> {
    match *ty {
        Type::JSON => {}
        Type::JSONB => out.extend_from_slice(&[JSONB_VERSION]),
        _ => {
            return Err(format!(
                "cannot bind a `json` value to a parameter of Postgres type `{}`",
                ty.name()
            )
            .into());
        }
    }
    out.extend_from_slice(text.as_bytes());
    Ok(IsNull::No)
}

/// The only binary `jsonb` format version Postgres has.
pub(crate) const JSONB_VERSION: u8 = 1;

/// Writes Postgres's binary array: the dimension count, a has-NULL flag,
/// the element type's OID, the length and lower bound 1 of each dimension,
/// then each element as its length (-1 for `NULL`) and its bytes, encoded
/// as a parameter of the element type. An array without elements is written
/// without dimensions, as Postgres stores it.
fn put_array(
    ty: &Type,
    out: &mut BytesMut,
    elements: &[Value],
) -> Result<IsNull, Box<dyn Error + Sync + Send>> {
    let Kind::Array(element_type) = ty.kind() else {
        return Err(format!(
            "cannot bind an array to a parameter of Postgres type `{}`",
            ty.name()
        )
        .into());
    };
    let mut dimensions = dimensions(elements);
    let mut leaves = Vec::new();
    flatten(elements, &dimensions, &mut leaves)?;
    if leaves.is_empty() {
        dimensions.clear();
    }

    out.put_i32(i32::try_from(dimensions.len())?);
    out.put_i32(i32::from(leaves.iter().any(|leaf| **leaf == Value::Null)));
    out.put_u32(element_type.oid());
    for length in dimensions {
        out.put_i32(i32::try_from(length)?);
        out.put_i32(1);
    }
    for leaf in leaves {
        let length_at = out.len();
        out.put_i32(0);
        let length = match PgParam(leaf.into()).to_sql(element_type, out)? {
            IsNull::Yes => -1,
            IsNull::No => i32::try_from(out.len() - length_at - 4)?,
        };
        out[length_at..length_at + 4].copy_from_slice(&length.to_be_bytes());
    }
    Ok(IsNull::No)
}

/// The length of each dimension, read along the first element of each
/// level: `[[1, 2], [3, 4], [5, 6]]` has the dimensions `[3, 2]`.
fn dimensions(elements: &[Value]) -> Vec<usize> {
    let mut dimensions = vec![elements.len()];
    let mut first = elements.first();
    while let Some(Value::Array(inner)) = first {
        dimensions.push(inner.len());
        first = inner.first();
    }
    dimensions
}

/// Collects the elements in row-major order, checking that every sub-array
/// has the lengths in `dimensions`, as Postgres requires.
fn flatten<'v>(
    elements: &'v [Value],
    dimensions: &[usize],
    leaves: &mut Vec<&'v Value>,
) -> Result<(), Box<dyn Error + Sync + Send>> {
    let ragged = "cannot bind an array whose sub-arrays have different lengths";
    if dimensions.first() != Some(&elements.len()) {
        return Err(ragged.into());
    }
    let inner_dimensions = dimensions.get(1..).unwrap_or_default();
    for element in elements {
        match (element, inner_dimensions.is_empty()) {
            (Value::Array(inner), false) => flatten(inner, inner_dimensions, leaves)?,
            (Value::Array(_), true) | (_, false) => return Err(ragged.into()),
            (leaf, true) => leaves.push(leaf),
        }
    }
    Ok(())
}
