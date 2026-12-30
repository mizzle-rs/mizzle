//! [`TimeTz`]: the value of a `timetz` column.

use crate::{FromValue, FromValueError, IntoValue, SqlType, Value, ValueRef};

/// A `time with time zone` (`timetz`): a time of day and its offset from UTC.
///
/// Postgres keeps the offset that it was given, unlike in a `timestamptz`,
/// which it stores as UTC. The offset is a number and not a time zone, so it
/// knows no daylight saving time.
///
/// Postgres sorts and compares by the moment in UTC, but `=` also needs the
/// same offset: `14:00+02` is not equal to `12:00+00`. To find the same moment
/// at any offset, compare `sql!("{} at time zone 'UTC'", column)` with a time
/// in UTC. The Rust type has no ordering, because it would differ from
/// Postgres's.
///
/// With the `jiff` feature, `TimeTz::from_jiff` and `to_jiff` convert it from
/// and to a `jiff::civil::Time` and a `jiff::tz::Offset`.
///
/// ```
/// use mizzle::{FromValue, IntoValue, TimeTz, Value, ValueRef};
///
/// // 09:00:00+02
/// let opens = TimeTz {
///     microseconds: 9 * 3_600_000_000,
///     offset_seconds: 2 * 3_600,
/// };
///
/// assert_eq!(opens.into_value(), Value::TimeTz(opens));
/// assert_eq!(TimeTz::from_value(ValueRef::TimeTz(opens)), Ok(opens));
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct TimeTz {
    /// Microseconds since midnight, on a clock at this offset. Postgres allows
    /// `24:00:00`, the end of the day.
    pub microseconds: i64,
    /// Seconds ahead of UTC, with the sign that Postgres prints: `+02` is
    /// `7200`. Postgres refuses 16 hours or more in either direction.
    pub offset_seconds: i32,
}

impl IntoValue for TimeTz {
    const SQL_TYPE: Option<SqlType> = Some(SqlType::new("time with time zone"));

    fn into_value(self) -> Value {
        Value::TimeTz(self)
    }
}

impl FromValue for TimeTz {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        match value {
            ValueRef::TimeTz(time) => Ok(time),
            other => Err(FromValueError::wrong_type("time with time zone", other)),
        }
    }
}
