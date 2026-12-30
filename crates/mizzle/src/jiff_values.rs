//! [`IntoValue`] and [`FromValue`] for jiff's time types, behind the `jiff`
//! feature (decision #32).
//!
//! | jiff | Postgres | [`Value`] |
//! |---|---|---|
//! | [`Timestamp`] | `timestamptz` | [`Value::TimestampTz`] |
//! | [`DateTime`] | `timestamp` | [`Value::Timestamp`] |
//! | [`Date`] | `date` | [`Value::Date`] |
//! | [`Time`] | `time` | [`Value::Time`] |
//! | [`Span`] | `interval` | [`Value::Interval`] |
//!
//! jiff has no type for `timetz`, a time of day with an offset, so [`TimeTz`]
//! converts from and to a [`Time`] and an [`Offset`].
//!
//! Postgres stores microseconds, so writing a value drops its nanoseconds,
//! keeping the microsecond the value falls in (`23:59:59.9999999` writes
//! `23:59:59.999999`, also before 1970). A database value outside jiff's
//! range (years -9999 to 9999), such as `infinity` or `24:00:00`, is a
//! [`FromValueError::Invalid`]. A column that holds such values needs a type of
//! your own that keeps the number in the [`Value`].
//!
//! A [`Span`] writes years as 12 months and weeks as 7 days, the way
//! Postgres stores them, and reads back in the units Postgres prints:
//! `1 year 2 mons 10 days 05:05:06`. An interval whose parts have different
//! signs (`1 mon -1 days`) is a [`FromValueError::Invalid`], since every
//! unit of a [`Span`] has the same sign.
//!
//! ```
//! use mizzle::{FromValue, IntoValue, Value, ValueRef};
//! use jiff::civil::date;
//!
//! assert_eq!(date(2000, 1, 2).into_value(), Value::Date(1));
//! assert_eq!(jiff::civil::Date::from_value(ValueRef::Date(1)), Ok(date(2000, 1, 2)));
//! ```

use jiff::civil::{Date, DateTime, Time, date, datetime};
use jiff::tz::Offset;
use jiff::{SignedDuration, Span, Timestamp};

use crate::type_rules::Summable;
use crate::{FromValue, FromValueError, Interval, IntoValue, SqlType, TimeTz, Value, ValueRef};

/// Postgres's epoch for every time type is 2000-01-01.
const POSTGRES_EPOCH_TIMESTAMP: Timestamp = Timestamp::constant(946_684_800, 0);
const POSTGRES_EPOCH_DATETIME: DateTime = datetime(2000, 1, 1, 0, 0, 0, 0);
const POSTGRES_EPOCH_DATE: Date = date(2000, 1, 1);

/// Whole microseconds in `duration`, rounded towards the past.
fn floor_micros(duration: SignedDuration) -> i64 {
    // jiff's range (years -9999 to 9999) is about 6.3e17 microseconds either
    // way from 2000, which fits `i64`.
    duration.as_nanos().div_euclid(1000) as i64
}

impl IntoValue for Timestamp {
    const SQL_TYPE: Option<SqlType> = Some(SqlType::new("timestamp with time zone"));

    fn into_value(self) -> Value {
        Value::TimestampTz(floor_micros(self.duration_since(POSTGRES_EPOCH_TIMESTAMP)))
    }
}

impl FromValue for Timestamp {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        let ValueRef::TimestampTz(micros) = value else {
            return Err(FromValueError::wrong_type(
                "timestamp with time zone",
                value,
            ));
        };
        POSTGRES_EPOCH_TIMESTAMP
            .checked_add(SignedDuration::from_micros(micros))
            .map_err(|_| out_of_range(value, "`jiff::Timestamp`"))
    }
}

impl IntoValue for DateTime {
    const SQL_TYPE: Option<SqlType> = Some(SqlType::new("timestamp"));

    fn into_value(self) -> Value {
        Value::Timestamp(floor_micros(self.duration_since(POSTGRES_EPOCH_DATETIME)))
    }
}

impl FromValue for DateTime {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        let ValueRef::Timestamp(micros) = value else {
            return Err(FromValueError::wrong_type(
                "timestamp without time zone",
                value,
            ));
        };
        POSTGRES_EPOCH_DATETIME
            .checked_add(SignedDuration::from_micros(micros))
            .map_err(|_| out_of_range(value, "`jiff::civil::DateTime`"))
    }
}

impl IntoValue for Date {
    const SQL_TYPE: Option<SqlType> = Some(SqlType::new("date"));

    fn into_value(self) -> Value {
        // Both dates are at midnight, so the hours divide evenly, and at
        // most about 7.3e6 days either way fit `i32`.
        let days = self.duration_since(POSTGRES_EPOCH_DATE).as_hours() / 24;
        Value::Date(days as i32)
    }
}

impl FromValue for Date {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        let ValueRef::Date(days) = value else {
            return Err(FromValueError::wrong_type("date", value));
        };
        POSTGRES_EPOCH_DATE
            .checked_add(SignedDuration::from_hours(i64::from(days) * 24))
            .map_err(|_| out_of_range(value, "`jiff::civil::Date`"))
    }
}

impl IntoValue for Time {
    const SQL_TYPE: Option<SqlType> = Some(SqlType::new("time"));

    fn into_value(self) -> Value {
        Value::Time(floor_micros(self.duration_since(Time::midnight())))
    }
}

impl FromValue for Time {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        let ValueRef::Time(micros) = value else {
            return Err(FromValueError::wrong_type("time without time zone", value));
        };
        Time::midnight()
            .checked_add(SignedDuration::from_micros(micros))
            .map_err(|_| out_of_range(value, "`jiff::civil::Time`"))
    }
}

impl TimeTz {
    /// The time of day `time` on a clock at `offset`. It drops the nanoseconds,
    /// because Postgres stores microseconds.
    ///
    /// ```
    /// use mizzle::TimeTz;
    /// use jiff::{civil::time, tz::offset};
    ///
    /// let opens = TimeTz::from_jiff(time(9, 0, 0, 0), offset(2));
    /// assert_eq!(opens.offset_seconds, 7_200);
    /// assert_eq!(opens.to_jiff(), Ok((time(9, 0, 0, 0), offset(2))));
    /// ```
    #[must_use]
    pub fn from_jiff(time: Time, offset: Offset) -> Self {
        Self {
            microseconds: floor_micros(time.duration_since(Time::midnight())),
            offset_seconds: offset.seconds(),
        }
    }

    /// The time of day and its offset.
    ///
    /// # Errors
    ///
    /// [`FromValueError::Invalid`] for `24:00:00`, which Postgres allows and
    /// jiff does not.
    pub fn to_jiff(self) -> Result<(Time, Offset), FromValueError> {
        let time = Time::midnight().checked_add(SignedDuration::from_micros(self.microseconds));
        let offset = Offset::from_seconds(self.offset_seconds);
        match (time, offset) {
            (Ok(time), Ok(offset)) => Ok((time, offset)),
            _ => Err(out_of_range(
                ValueRef::TimeTz(self),
                "`jiff::civil::Time` and `jiff::tz::Offset`",
            )),
        }
    }
}

impl IntoValue for Span {
    const SQL_TYPE: Option<SqlType> = Some(SqlType::new("interval"));

    fn into_value(self) -> Value {
        // jiff's largest span is 479 952 months, 14 608 963 days and about
        // 3.2e18 microseconds, so every part fits.
        let months = i32::from(self.get_years()) * 12 + self.get_months();
        let days = self.get_weeks() * 7 + self.get_days();
        let seconds = (i128::from(self.get_hours()) * 60 + i128::from(self.get_minutes())) * 60
            + i128::from(self.get_seconds());
        let nanoseconds = seconds * 1_000_000_000
            + i128::from(self.get_milliseconds()) * 1_000_000
            + i128::from(self.get_microseconds()) * 1_000
            + i128::from(self.get_nanoseconds());
        Value::Interval(Interval {
            months,
            days,
            microseconds: nanoseconds.div_euclid(1000) as i64,
        })
    }
}

impl Summable for Span {
    type Sum = Span;
    type Average = Span;
}

impl FromValue for Span {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        let ValueRef::Interval(interval) = value else {
            return Err(FromValueError::wrong_type("interval", value));
        };
        let Interval {
            months,
            days,
            microseconds,
        } = interval;
        let negative = months < 0 || days < 0 || microseconds < 0;
        let positive = months > 0 || days > 0 || microseconds > 0;
        if negative && positive {
            return Err(FromValueError::Invalid(
                "the interval mixes positive and negative parts, which a `jiff::Span` cannot hold"
                    .to_owned(),
            ));
        }
        let span_out_of_range = || out_of_range(value, "`jiff::Span`");
        // `checked_abs` fails only on `-infinity`'s smallest values.
        let (Some(months), Some(days), Some(micros)) = (
            months.checked_abs(),
            days.checked_abs(),
            microseconds.checked_abs(),
        ) else {
            return Err(span_out_of_range());
        };
        let span = positive_span(months, days, micros).map_err(|_| span_out_of_range())?;
        Ok(if negative { span.negate() } else { span })
    }
}

/// A span of `months`, `days` and `micros`, all at least zero, in the units
/// Postgres prints: years and months, days, then hours down to microseconds.
fn positive_span(months: i32, days: i32, micros: i64) -> Result<Span, jiff::Error> {
    Span::new()
        .try_years(months / 12)?
        .try_months(months % 12)?
        .try_days(days)?
        .try_hours(micros / 3_600_000_000)?
        .try_minutes(micros / 60_000_000 % 60)?
        .try_seconds(micros / 1_000_000 % 60)?
        .try_milliseconds(micros / 1_000 % 1_000)?
        .try_microseconds(micros % 1_000)
}

/// The error for a `value` that Postgres stores and `jiff_types` cannot hold.
fn out_of_range(value: ValueRef<'_>, jiff_types: &str) -> FromValueError {
    let example = match value {
        ValueRef::Time(_) | ValueRef::TimeTz(_) => "`24:00:00`",
        ValueRef::Interval(_) => "`infinity`",
        _ => "`infinity` or a year after 9999",
    };
    FromValueError::Invalid(format!(
        "the {} value is outside the range of {jiff_types}, such as {example}",
        value.type_name()
    ))
}
