//! [`Value`]: a query parameter in a form every driver understands, and
//! [`IntoValue`], which turns a Rust value into one. The other direction, from a
//! database value to Rust, is in `value_ref.rs`.

use crate::{Interval, Line, Numeric, PlaceholderKey, Point, SqlType, TimeTz};

/// A query parameter as it crosses from `mizzle` to the driver.
///
/// This crate has no driver dependency, so parameters travel as one of these
/// variants and the driver crate encodes them for Postgres. Each variant
/// matches a Postgres type. A custom type picks the variant of its column
/// type, as Drizzle's `customType` does with `toDriver`. See
/// [Custom types](crate#custom-types).
///
/// ```
/// use mizzle::{IntoValue, Value};
///
/// assert_eq!(42_i64.into_value(), Value::I64(42));
/// assert_eq!("John".into_value(), Value::Text("John".to_owned()));
/// assert_eq!(None::<i32>.into_value(), Value::Null);
/// ```
///
/// `Debug` shows the value, also in the `Debug` of a query. Do not log a query with
/// `{:?}` when it can hold a password or personal data.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Value {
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
    /// `text`, `varchar`, and Postgres enums, which travel as their label.
    Text(String),
    /// `timestamp with time zone` (`timestamptz`): microseconds since
    /// 2000-01-01 00:00:00 UTC, Postgres's binary form. `i64::MAX` and
    /// `i64::MIN` are `infinity` and `-infinity`.
    TimestampTz(i64),
    /// `timestamp without time zone` (`timestamp`): microseconds since
    /// 2000-01-01 00:00:00, read as a wall-clock time.
    Timestamp(i64),
    /// `date`: days since 2000-01-01. `i32::MAX` and `i32::MIN` are
    /// `infinity` and `-infinity`.
    Date(i32),
    /// `time without time zone` (`time`): microseconds since midnight.
    Time(i64),
    /// `time with time zone` (`timetz`): a time of day and its offset from UTC.
    TimeTz(TimeTz),
    /// `interval`: months, days and microseconds, Postgres's three parts.
    Interval(Interval),
    /// `uuid`: its 16 bytes in order, Postgres's binary form.
    Uuid([u8; 16]),
    /// `json` or `jsonb`: the value as JSON text. A JSON `null` is the text
    /// `null`, not SQL `NULL`.
    Json(String),
    /// `numeric`: an exact decimal, held as text.
    Numeric(Numeric),
    /// `bytea`.
    Bytes(Vec<u8>),
    /// `point`.
    Point(Point),
    /// `line`.
    Line(Line),
    /// An array, such as `integer[]`: one value per element, `Null`
    /// included. A multidimensional array nests one `Array` per dimension,
    /// and its sub-arrays must have the same length. The element type comes
    /// from the parameter's type, so an empty array fits any array column.
    Array(Vec<Value>),
    /// The place of a value that a [prepared](crate::Prepared) query gets when
    /// it runs. `to_sql` returns it, a [`Session`](crate::Session) never gets it:
    /// a query with a placeholder is refused unless it is prepared. It is boxed
    /// to keep every other value small.
    Placeholder(Box<PlaceholderKey>),
}

/// Turns a Rust value into a query [`Value`].
///
/// Implemented for these types, and for an `Option` of each, where `None` becomes
/// `NULL`:
///
/// | Rust | Postgres |
/// |---|---|
/// | `bool` | `boolean` |
/// | `i16`, `i32`, `i64` | `smallint`, `integer`, `bigint` |
/// | `f32`, `f64` | `real`, `double precision` |
/// | [`Numeric`] | `numeric` |
/// | `String`, `&str` | `text`, `varchar`, `char` |
/// | `Vec<u8>` | `bytea` |
/// | [`Interval`], [`TimeTz`] | `interval`, `timetz` |
/// | [`Point`], [`Line`] | `point`, `line` |
/// | `Vec<T>`, `Vec<Vec<T>>` | an array of `T` with one or two dimensions |
/// | `jiff::Timestamp`, `jiff::civil::DateTime` | `timestamptz`, `timestamp` |
/// | `jiff::civil::Date`, `jiff::civil::Time` | `date`, `time` |
/// | `jiff::Span` | `interval` |
/// | `uuid::Uuid` | `uuid` |
/// | `serde_json::Value` | `json`, `jsonb` |
///
/// The types of another crate need the [feature](crate#features) with its name.
/// jiff's types lose their nanoseconds, because Postgres stores microseconds.
///
/// A column of a domain (`create domain email as text ..`) takes what the type under
/// the domain takes, here a `String`.
///
/// A migration needs the Postgres type of each column. It is the one in the
/// table above, and `jsonb` for `serde_json::Value`, unless the column has a
/// `#[column(sql_type = "..")]`. A type of your own gives it in
/// [`SQL_TYPE`](Self::SQL_TYPE).
///
/// Derive it for a newtype or an enum stored as its label (see the
/// [derive](derive@crate::IntoValue)), and implement it for any other type of
/// your own:
///
/// ```
/// use mizzle::{IntoValue, SqlType, Value};
///
/// /// Stored as `integer`, in cents.
/// pub struct Price {
///     euros: i32,
///     cents: i32,
/// }
///
/// impl IntoValue for Price {
///     const SQL_TYPE: Option<SqlType> = Some(SqlType::new("integer"));
///
///     fn into_value(self) -> Value {
///         Value::I32(self.euros * 100 + self.cents)
///     }
/// }
///
/// assert_eq!(Price { euros: 9, cents: 99 }.into_value(), Value::I32(999));
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be a query parameter",
    label = "`{Self}` does not implement `IntoValue`",
    note = "derive or implement `mizzle::IntoValue` for `{Self}` to say which `Value` it becomes"
)]
pub trait IntoValue {
    /// The Postgres type of a column that holds these values, for migrations.
    /// `None`, the default, means that each such column has to name its type
    /// with `#[column(sql_type = "..")]`. Queries do not use it.
    const SQL_TYPE: Option<SqlType> = None;

    /// Whether a column that holds these values can be `NULL`. True for an
    /// `Option`, and for a derived newtype of one. A migration makes any other
    /// column `not null`.
    const NULLABLE: bool = false;

    /// The labels of an enum, in the order of its variants. The derive fills it, and it is
    /// empty for a type that is not an enum. Drizzle's `enumValues`.
    ///
    /// ```
    /// use mizzle::IntoValue;
    ///
    /// #[derive(IntoValue)]
    /// enum OrderStatus {
    ///     Placed,
    ///     InTransit,
    /// }
    ///
    /// assert_eq!(OrderStatus::LABELS, ["placed", "in_transit"]);
    /// ```
    const LABELS: &'static [&'static str] = &[];

    /// The text that this value is stored as: the one in the [`Value::Text`] that
    /// [`into_value`](Self::into_value) returns. An insert of the table's struct
    /// then copies the text without a `String` of its own.
    ///
    /// `None`, the default, is right for every type, and only slower for one that
    /// holds a text. The derive fills it.
    ///
    /// ```
    /// use mizzle::IntoValue;
    ///
    /// #[derive(IntoValue)]
    /// struct Email(String);
    ///
    /// assert_eq!(Email("john@example.com".to_owned()).as_text(), Some("john@example.com"));
    /// assert_eq!(7.as_text(), None);
    /// ```
    fn as_text(&self) -> Option<&str> {
        None
    }

    /// Converts `self` into a query parameter.
    fn into_value(self) -> Value;
}

impl IntoValue for bool {
    const SQL_TYPE: Option<SqlType> = Some(SqlType::new("boolean"));

    fn into_value(self) -> Value {
        Value::Bool(self)
    }
}

impl IntoValue for i16 {
    const SQL_TYPE: Option<SqlType> = Some(SqlType::new("smallint"));

    fn into_value(self) -> Value {
        Value::I16(self)
    }
}

impl IntoValue for i32 {
    const SQL_TYPE: Option<SqlType> = Some(SqlType::new("integer"));

    fn into_value(self) -> Value {
        Value::I32(self)
    }
}

impl IntoValue for i64 {
    const SQL_TYPE: Option<SqlType> = Some(SqlType::new("bigint"));

    fn into_value(self) -> Value {
        Value::I64(self)
    }
}

impl IntoValue for f32 {
    const SQL_TYPE: Option<SqlType> = Some(SqlType::new("real"));

    fn into_value(self) -> Value {
        Value::F32(self)
    }
}

impl IntoValue for f64 {
    const SQL_TYPE: Option<SqlType> = Some(SqlType::new("double precision"));

    fn into_value(self) -> Value {
        Value::F64(self)
    }
}

impl IntoValue for String {
    const SQL_TYPE: Option<SqlType> = Some(SqlType::new("text"));

    fn as_text(&self) -> Option<&str> {
        Some(self)
    }

    fn into_value(self) -> Value {
        Value::Text(self)
    }
}

impl IntoValue for &str {
    const SQL_TYPE: Option<SqlType> = Some(SqlType::new("text"));

    fn as_text(&self) -> Option<&str> {
        Some(self)
    }

    fn into_value(self) -> Value {
        Value::Text(self.to_owned())
    }
}

impl IntoValue for Vec<u8> {
    const SQL_TYPE: Option<SqlType> = Some(SqlType::new("bytea"));

    fn into_value(self) -> Value {
        Value::Bytes(self)
    }
}

impl<T: IntoValue> IntoValue for Option<T> {
    const SQL_TYPE: Option<SqlType> = T::SQL_TYPE;
    const NULLABLE: bool = true;
    const LABELS: &'static [&'static str] = T::LABELS;

    fn as_text(&self) -> Option<&str> {
        self.as_ref()?.as_text()
    }

    fn into_value(self) -> Value {
        match self {
            Some(value) => value.into_value(),
            None => Value::Null,
        }
    }
}
