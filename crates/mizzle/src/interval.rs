//! [`Interval`]: the value of an `interval` column, as Postgres stores it.

use crate::{FromValue, FromValueError, IntoValue, SqlType, Value, ValueRef};

/// An `interval` as Postgres stores it: months, days and microseconds, three
/// parts that each keep their own sign.
///
/// Postgres keeps the parts apart because their length depends on the date
/// they are added to: a month has 28 to 31 days, and a day 23 to 25 hours
/// across a daylight saving change. `1 year 2 mons 3 days 04:05:06` is 14
/// months, 3 days and 14 706 000 000 microseconds. Postgres 17's `infinity`
/// sets every part to its largest value, `-infinity` to its smallest.
///
/// It has no Rust ordering: Postgres orders intervals by counting a month
/// as 30 days and a day as 24 hours, which a comparison in SQL does.
///
/// With the `jiff` feature, `jiff::Span` reads and writes `interval` columns
/// too.
///
/// ```
/// use mizzle::{FromValue, Interval, IntoValue, Value, ValueRef};
///
/// let two_weeks = Interval { days: 14, ..Interval::default() };
///
/// assert_eq!(two_weeks.into_value(), Value::Interval(two_weeks));
/// assert_eq!(Interval::from_value(ValueRef::Interval(two_weeks)), Ok(two_weeks));
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Interval {
    /// Months, with years as 12 months each.
    pub months: i32,
    /// Days, with weeks as 7 days each.
    pub days: i32,
    /// Hours, minutes, seconds and fractions of a second, in microseconds.
    pub microseconds: i64,
}

impl IntoValue for Interval {
    const SQL_TYPE: Option<SqlType> = Some(SqlType::new("interval"));

    fn into_value(self) -> Value {
        Value::Interval(self)
    }
}

impl FromValue for Interval {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        match value {
            ValueRef::Interval(interval) => Ok(interval),
            other => Err(FromValueError::wrong_type("interval", other)),
        }
    }
}
