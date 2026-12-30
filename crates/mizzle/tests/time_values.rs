//! Time values without a database (decision #32): `jiff` types become the
//! plain `Value` variants in Postgres's binary form, microseconds or days
//! since 2000-01-01, and read back from the matching `ValueRef`.
#![cfg(feature = "jiff")]

use jiff::Timestamp;
use jiff::civil::{Date, DateTime, Time, date, datetime, time};
use mizzle::prelude::*;
use mizzle::{FromValue, FromValueError, IntoValue, ValueRef};

/// `2022-01-01T10:00:00.123456Z`, checked in Postgres:
/// `extract(epoch from '2022-01-01T10:00:00.123456Z'::timestamptz - '2000-01-01Z'::timestamptz)`.
const MICROS_2022: i64 = 694_346_400_123_456;

#[test]
fn a_timestamp_is_microseconds_since_2000_utc() {
    let instant: Timestamp = "2022-01-01T12:00:00.123456+02".parse().unwrap();
    assert_eq!(instant.into_value(), Value::TimestampTz(MICROS_2022));
    assert_eq!(
        Timestamp::from_value(ValueRef::TimestampTz(MICROS_2022)),
        Ok("2022-01-01T10:00:00.123456Z".parse().unwrap())
    );
    assert_eq!(
        Timestamp::UNIX_EPOCH.into_value(),
        Value::TimestampTz(-946_684_800_000_000)
    );
}

#[test]
fn nanoseconds_are_dropped_keeping_the_microsecond_the_value_falls_in() {
    let instant: Timestamp = "2000-01-01T00:00:00.000001999Z".parse().unwrap();
    assert_eq!(instant.into_value(), Value::TimestampTz(1));
    let instant: Timestamp = "1999-12-31T23:59:59.999999001Z".parse().unwrap();
    assert_eq!(instant.into_value(), Value::TimestampTz(-1));
    // Before the Unix epoch too, where rounding towards zero would round up.
    let instant: Timestamp = "1969-12-31T23:59:59.999999001Z".parse().unwrap();
    assert_eq!(
        instant.into_value(),
        Value::TimestampTz(-946_684_800_000_001)
    );
    let local = datetime(1999, 12, 31, 23, 59, 59, 999_999_001);
    assert_eq!(local.into_value(), Value::Timestamp(-1));
    assert_eq!(time(0, 0, 0, 999).into_value(), Value::Time(0));
}

#[test]
fn a_civil_datetime_is_microseconds_since_2000() {
    let local = datetime(2022, 1, 1, 10, 0, 0, 123_456_000);
    assert_eq!(local.into_value(), Value::Timestamp(MICROS_2022));
    assert_eq!(
        DateTime::from_value(ValueRef::Timestamp(MICROS_2022)),
        Ok(local)
    );
    assert_eq!(
        DateTime::from_value(ValueRef::Timestamp(-1)),
        Ok(datetime(1999, 12, 31, 23, 59, 59, 999_999_000))
    );
}

#[test]
fn a_date_is_days_since_2000() {
    // `select '2025-12-10'::date - '2000-01-01'::date` is 9475.
    assert_eq!(date(2025, 12, 10).into_value(), Value::Date(9475));
    assert_eq!(
        Date::from_value(ValueRef::Date(9475)),
        Ok(date(2025, 12, 10))
    );
    assert_eq!(Date::from_value(ValueRef::Date(-1)), Ok(date(1999, 12, 31)));
}

#[test]
fn a_time_is_microseconds_since_midnight() {
    let at = time(13, 45, 30, 250_000_000);
    assert_eq!(at.into_value(), Value::Time(49_530_250_000));
    assert_eq!(Time::from_value(ValueRef::Time(49_530_250_000)), Ok(at));
}

#[test]
fn infinity_and_other_values_outside_jiff_are_errors() {
    // Postgres writes `infinity` as the largest value of the type.
    for value in [
        ValueRef::TimestampTz(i64::MAX),
        ValueRef::TimestampTz(i64::MIN),
    ] {
        assert!(matches!(
            Timestamp::from_value(value),
            Err(FromValueError::Invalid(_))
        ));
    }
    assert!(matches!(
        DateTime::from_value(ValueRef::Timestamp(i64::MAX)),
        Err(FromValueError::Invalid(_))
    ));
    assert!(matches!(
        Date::from_value(ValueRef::Date(i32::MAX)),
        Err(FromValueError::Invalid(_))
    ));
}

#[test]
fn the_end_of_the_day_as_24_00_is_an_error_that_names_it() {
    // `time` allows `24:00:00`, jiff stops at `23:59:59.999999999`.
    let error = Time::from_value(ValueRef::Time(86_400_000_000)).unwrap_err();
    assert_eq!(
        error.to_string(),
        "the time without time zone value is outside the range of `jiff::civil::Time`, \
         such as `24:00:00`"
    );
}

#[test]
fn time_types_are_strict() {
    assert_eq!(
        Timestamp::from_value(ValueRef::Timestamp(0)),
        Err(FromValueError::WrongType {
            expected: "timestamp with time zone",
            found: "timestamp without time zone",
        })
    );
    assert_eq!(
        DateTime::from_value(ValueRef::TimestampTz(0)),
        Err(FromValueError::WrongType {
            expected: "timestamp without time zone",
            found: "timestamp with time zone",
        })
    );
    assert_eq!(
        Date::from_value(ValueRef::Text("2025-12-10")),
        Err(FromValueError::WrongType {
            expected: "date",
            found: "text"
        })
    );
    assert_eq!(
        Time::from_value(ValueRef::I64(0)),
        Err(FromValueError::WrongType {
            expected: "time without time zone",
            found: "bigint"
        })
    );
    assert_eq!(Option::<Timestamp>::from_value(ValueRef::Null), Ok(None));
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "events")]
struct Event {
    id: i32,
    at: Timestamp,
    day: Option<Date>,
}

#[test]
fn time_columns_compare_and_write_like_other_columns() {
    let since: Timestamp = "2022-01-01T10:00:00.123456Z".parse().unwrap();
    let (sql, params) = select(())
        .from(events)
        .where_(and([
            gt(events.at, since),
            eq(events.day, Some(date(2025, 12, 10))),
        ]))
        .to_sql();
    assert_eq!(
        sql,
        r#"select "id", "at", "day" from "events" where (("events"."at" > $1) and ("events"."day" = $2))"#
    );
    assert_eq!(params, [Value::TimestampTz(MICROS_2022), Value::Date(9475)]);

    let (_, params) = insert(events)
        .values(&Event {
            id: 1,
            at: since,
            day: None,
        })
        .to_sql();
    assert_eq!(
        params,
        [Value::I32(1), Value::TimestampTz(MICROS_2022), Value::Null]
    );
}
