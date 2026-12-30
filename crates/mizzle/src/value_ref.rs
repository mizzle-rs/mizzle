//! [`ValueRef`]: a database value as every driver hands it over, and
//! [`FromValue`], which turns one into a Rust value. The other direction, from
//! Rust to a query parameter, is in `value.rs`.

use thiserror::Error;

use crate::{ArrayRef, DecodeError, Interval, Line, Point, RecordRef, TimeTz};

/// A database value as it crosses from the driver to `mizzle`, borrowed
/// from the driver's row.
///
/// The counterpart of [`Value`](crate::Value), which carries parameters the
/// other way. Each variant matches a Postgres type.
///
/// ```
/// use mizzle::{FromValue, ValueRef};
///
/// assert_eq!(i64::from_value(ValueRef::I64(42)), Ok(42));
/// assert_eq!(String::from_value(ValueRef::Text("John")), Ok("John".to_owned()));
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum ValueRef<'a> {
    /// SQL `NULL`.
    Null,
    /// `boolean`.
    Bool(bool),
    /// `smallint` (`int2`).
    I16(i16),
    /// `integer` (`int4`).
    I32(i32),
    /// `bigint` (`int8`).
    I64(i64),
    /// `real` (`float4`).
    F32(f32),
    /// `double precision` (`float8`).
    F64(f64),
    /// `text`, `varchar`, `char`, `name`, and Postgres enums, which read as
    /// their label.
    Text(&'a str),
    /// `timestamp with time zone`: microseconds since 2000-01-01 00:00:00
    /// UTC, as in [`Value::TimestampTz`](crate::Value::TimestampTz).
    TimestampTz(i64),
    /// `timestamp without time zone`: microseconds since 2000-01-01
    /// 00:00:00.
    Timestamp(i64),
    /// `date`: days since 2000-01-01.
    Date(i32),
    /// `time without time zone`: microseconds since midnight.
    Time(i64),
    /// `time with time zone`: a time of day and its offset from UTC.
    TimeTz(TimeTz),
    /// `interval`: months, days and microseconds.
    Interval(Interval),
    /// `uuid`: its 16 bytes in order.
    Uuid([u8; 16]),
    /// `json` or `jsonb`: the value as JSON text.
    Json(&'a str),
    /// `numeric` in Postgres's binary form, base-10000 digit groups. The
    /// driver cannot hand it over as text without allocating, so
    /// [`Numeric`](crate::Numeric)'s `FromValue` turns it into text.
    Numeric(&'a [u8]),
    /// `bytea`.
    Bytes(&'a [u8]),
    /// `point`.
    Point(Point),
    /// `line`.
    Line(Line),
    /// An array, or one sub-array of a multidimensional array, read
    /// element by element.
    Array(ArrayRef<'a>),
    /// `record`: a row inside a value, read field by field.
    Record(RecordRef<'a>),
}

impl ValueRef<'_> {
    /// The Postgres name of the value's type, or `NULL`, for error messages.
    ///
    /// ```
    /// use mizzle::ValueRef;
    ///
    /// assert_eq!(ValueRef::I32(1).type_name(), "integer");
    /// assert_eq!(ValueRef::Null.type_name(), "NULL");
    /// ```
    #[must_use]
    pub fn type_name(&self) -> &'static str {
        match self {
            ValueRef::Null => "NULL",
            ValueRef::Bool(_) => "boolean",
            ValueRef::I16(_) => "smallint",
            ValueRef::I32(_) => "integer",
            ValueRef::I64(_) => "bigint",
            ValueRef::F32(_) => "real",
            ValueRef::F64(_) => "double precision",
            ValueRef::Text(_) => "text",
            ValueRef::TimestampTz(_) => "timestamp with time zone",
            ValueRef::Timestamp(_) => "timestamp without time zone",
            ValueRef::Date(_) => "date",
            ValueRef::Time(_) => "time without time zone",
            ValueRef::TimeTz(_) => "time with time zone",
            ValueRef::Interval(_) => "interval",
            ValueRef::Uuid(_) => "uuid",
            ValueRef::Json(_) => "json",
            ValueRef::Numeric(_) => "numeric",
            ValueRef::Bytes(_) => "bytea",
            ValueRef::Point(_) => "point",
            ValueRef::Line(_) => "line",
            ValueRef::Array(_) => "array",
            ValueRef::Record(_) => "record",
        }
    }
}

/// Why a database value could not become a Rust value.
///
/// ```
/// use mizzle::{FromValue, FromValueError, ValueRef};
///
/// let error = i64::from_value(ValueRef::Null).unwrap_err();
/// assert_eq!(error, FromValueError::UnexpectedNull);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum FromValueError {
    /// The value is `NULL`, and the Rust type has no `NULL`.
    #[error("unexpected NULL, decode a nullable column into `Option<_>`")]
    UnexpectedNull,
    /// The value's Postgres type does not match the Rust type.
    #[error("expected {expected}, found {found}")]
    WrongType {
        /// The Postgres type the Rust type reads.
        expected: &'static str,
        /// The Postgres type of the value.
        found: &'static str,
    },
    /// The driver cannot read this Postgres type yet.
    #[error("Postgres type `{0}` is not supported")]
    UnsupportedType(String),
    /// The driver knows only the id of a type in a [`RecordRef`], and this one is
    /// not built into Postgres, such as an enum, a domain or an array of one.
    #[error(
        "the driver does not know the type with id {0} inside a record, \
         cast the field to a built-in type such as `text` (`select {0}::regtype` names the type)"
    )]
    UnknownType(u32),
    /// A row inside the value did not decode, see
    /// [`NestedRows`](crate::NestedRows).
    #[error("{0}")]
    Row(Box<DecodeError>),
    /// The value has the right type but no matching Rust value, such as an
    /// unknown enum label.
    #[error("{0}")]
    Invalid(String),
}

impl FromValueError {
    /// The error for a value of the wrong type: [`FromValueError::UnexpectedNull`]
    /// for `NULL`, else [`FromValueError::WrongType`].
    ///
    /// ```
    /// use mizzle::{FromValueError, ValueRef};
    ///
    /// assert_eq!(
    ///     FromValueError::wrong_type("text", ValueRef::I32(1)),
    ///     FromValueError::WrongType { expected: "text", found: "integer" }
    /// );
    /// assert_eq!(
    ///     FromValueError::wrong_type("text", ValueRef::Null),
    ///     FromValueError::UnexpectedNull
    /// );
    /// ```
    #[must_use]
    pub fn wrong_type(expected: &'static str, found: ValueRef<'_>) -> Self {
        match found {
            ValueRef::Null => FromValueError::UnexpectedNull,
            other => FromValueError::WrongType {
                expected,
                found: other.type_name(),
            },
        }
    }
}

/// Turns a database value into a Rust value.
///
/// Implemented for the owned types in the table of
/// [`IntoValue`](trait@crate::IntoValue), and for `Option<T>`, where `NULL`
/// becomes `None`. Each reads only its own Postgres type: an `i64` does not read
/// an `integer`.
///
/// jiff's types have no `infinity`, no year after 9999 and no `24:00:00`, and all
/// parts of a `Span` have the same sign. Reading such a value is
/// [`FromValueError::Invalid`]. A column that can hold one needs a type of your
/// own that keeps the number in the [`ValueRef`], or [`Interval`].
///
/// Derive it, beside `IntoValue`, for a newtype or an enum stored as its label
/// (see the [derive](derive@crate::FromValue)), and implement it for any other
/// type of your own:
///
/// ```
/// use mizzle::{FromValue, FromValueError, ValueRef};
///
/// /// Stored as `integer`, in cents.
/// #[derive(Debug, PartialEq)]
/// pub struct Price {
///     euros: i32,
///     cents: i32,
/// }
///
/// impl FromValue for Price {
///     type Nullable = Option<Self>;
///
///     fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
///         let total = i32::from_value(value)?;
///         Ok(Price { euros: total / 100, cents: total % 100 })
///     }
/// }
///
/// assert_eq!(Price::from_value(ValueRef::I32(999)), Ok(Price { euros: 9, cents: 99 }));
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be read from a database column",
    label = "`{Self}` does not implement `FromValue`",
    note = "derive or implement `mizzle::FromValue` for `{Self}` to say which `ValueRef` it reads"
)]
pub trait FromValue: Sized {
    /// What a column of this type reads as when an outer join can leave its
    /// table without a row, as in a [column list](crate::ColumnList).
    ///
    /// Write `Option<Self>`. Only `Option<T>` itself differs: it is already
    /// nullable, so it stays `Option<T>`.
    type Nullable: FromValue;

    /// Converts a database value into `Self`.
    ///
    /// # Errors
    ///
    /// When the value is `NULL`, has another Postgres type, or has no
    /// matching `Self`.
    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError>;
}

// The impls below run for every value a query reads. Without `#[inline]`, each
// is a function call from the user's crate, and reading many rows is slower.

impl FromValue for bool {
    type Nullable = Option<Self>;

    #[inline]
    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        match value {
            ValueRef::Bool(value) => Ok(value),
            other => Err(FromValueError::wrong_type("boolean", other)),
        }
    }
}

impl FromValue for i16 {
    type Nullable = Option<Self>;

    #[inline]
    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        match value {
            ValueRef::I16(value) => Ok(value),
            other => Err(FromValueError::wrong_type("smallint", other)),
        }
    }
}

impl FromValue for i32 {
    type Nullable = Option<Self>;

    #[inline]
    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        match value {
            ValueRef::I32(value) => Ok(value),
            other => Err(FromValueError::wrong_type("integer", other)),
        }
    }
}

impl FromValue for i64 {
    type Nullable = Option<Self>;

    #[inline]
    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        match value {
            ValueRef::I64(value) => Ok(value),
            other => Err(FromValueError::wrong_type("bigint", other)),
        }
    }
}

impl FromValue for f32 {
    type Nullable = Option<Self>;

    #[inline]
    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        match value {
            ValueRef::F32(value) => Ok(value),
            other => Err(FromValueError::wrong_type("real", other)),
        }
    }
}

impl FromValue for f64 {
    type Nullable = Option<Self>;

    #[inline]
    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        match value {
            ValueRef::F64(value) => Ok(value),
            other => Err(FromValueError::wrong_type("double precision", other)),
        }
    }
}

impl FromValue for String {
    type Nullable = Option<Self>;

    #[inline]
    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        match value {
            ValueRef::Text(value) => Ok(value.to_owned()),
            other => Err(FromValueError::wrong_type("text", other)),
        }
    }
}

impl FromValue for Vec<u8> {
    type Nullable = Option<Self>;

    #[inline]
    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        match value {
            ValueRef::Bytes(bytes) => Ok(bytes.to_vec()),
            other => Err(FromValueError::wrong_type("bytea", other)),
        }
    }
}

impl<T: FromValue> FromValue for Option<T> {
    type Nullable = Self;

    #[inline]
    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        match value {
            ValueRef::Null => Ok(None),
            other => T::from_value(other).map(Some),
        }
    }
}
