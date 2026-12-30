//! `interval` values without a database: `Interval` is Postgres's three
//! parts (months, days, microseconds), and with the `jiff` feature a
//! `jiff::Span` folds into and unfolds from them.

use mizzle::prelude::*;
use mizzle::{FromValue, FromValueError, Interval, IntoValue, ValueRef};

/// `1 year 2 mons 3 days 04:05:06.007008`.
const MIXED: Interval = Interval {
    months: 14,
    days: 3,
    microseconds: 14_706_007_008,
};

#[test]
fn an_interval_is_months_days_and_microseconds() {
    assert_eq!(MIXED.into_value(), Value::Interval(MIXED));
    assert_eq!(Interval::from_value(ValueRef::Interval(MIXED)), Ok(MIXED));
}

#[test]
fn an_interval_reads_only_interval_columns() {
    assert_eq!(
        Interval::from_value(ValueRef::Text("1 day")),
        Err(FromValueError::WrongType {
            expected: "interval",
            found: "text"
        })
    );
    assert_eq!(
        Interval::from_value(ValueRef::Null),
        Err(FromValueError::UnexpectedNull)
    );
    assert_eq!(Option::<Interval>::from_value(ValueRef::Null), Ok(None));
}

#[derive(Table)]
#[table(name = "rentals")]
struct Rental {
    id: i32,
    length: Interval,
}

#[test]
fn an_interval_is_a_query_parameter() {
    let forty_days = Interval {
        days: 40,
        ..Interval::default()
    };

    let (sql, params) = select(())
        .from(rentals)
        .where_(gt(rentals.length, forty_days))
        .to_sql();

    assert_eq!(
        sql,
        r#"select "id", "length" from "rentals" where "rentals"."length" > $1"#
    );
    assert_eq!(params, [Value::Interval(forty_days)]);
}

#[cfg(feature = "jiff")]
mod jiff_span {
    use jiff::{Span, ToSpan};
    use mizzle::{FromValue, FromValueError, Interval, IntoValue, Value, ValueRef};

    use super::MIXED;

    fn interval(months: i32, days: i32, microseconds: i64) -> Value {
        Value::Interval(Interval {
            months,
            days,
            microseconds,
        })
    }

    #[test]
    fn a_span_folds_years_into_months_weeks_into_days_and_time_into_microseconds() {
        let span = 1
            .year()
            .months(2)
            .weeks(1)
            .days(3)
            .hours(4)
            .minutes(5)
            .seconds(6)
            .milliseconds(7)
            .microseconds(8);

        assert_eq!(span.into_value(), interval(14, 10, 14_706_007_008));
        assert_eq!((-span).into_value(), interval(-14, -10, -14_706_007_008));
        assert_eq!(Span::new().into_value(), interval(0, 0, 0));
    }

    #[test]
    fn a_span_drops_nanoseconds_keeping_the_microsecond_it_falls_in() {
        assert_eq!(
            1.microsecond().nanoseconds(999).into_value(),
            interval(0, 0, 1)
        );
        assert_eq!((-1).nanoseconds().into_value(), interval(0, 0, -1));
    }

    #[test]
    fn the_largest_span_fits_an_interval() {
        let largest = 19_998
            .years()
            .months(239_976)
            .weeks(1_043_497)
            .days(7_304_484)
            .hours(175_307_616)
            .minutes(10_518_456_960_i64)
            .seconds(631_107_417_600_i64)
            .milliseconds(631_107_417_600_000_i64)
            .microseconds(631_107_417_600_000_000_i64)
            .nanoseconds(i64::MAX);

        assert_eq!(
            largest.into_value(),
            interval(479_952, 14_608_963, 3_164_760_460_036_854_775)
        );
    }

    #[test]
    fn an_interval_reads_as_a_span_in_the_units_postgres_prints() {
        let span = Span::from_value(ValueRef::Interval(MIXED)).unwrap();
        let expected = 1
            .year()
            .months(2)
            .days(3)
            .hours(4)
            .minutes(5)
            .seconds(6)
            .milliseconds(7)
            .microseconds(8);
        assert_eq!(span.fieldwise(), expected);

        let negative = Interval {
            months: -2,
            days: 0,
            microseconds: -90_000_000,
        };
        let span = Span::from_value(ValueRef::Interval(negative)).unwrap();
        assert_eq!(span.fieldwise(), -(2.months().minutes(1).seconds(30)));
    }

    #[test]
    fn an_interval_with_parts_of_both_signs_is_invalid() {
        // `1 mon -1 days`: a span has one sign for all its units.
        let mixed_signs = Interval {
            months: 1,
            days: -1,
            microseconds: 0,
        };
        assert_eq!(
            Span::from_value(ValueRef::Interval(mixed_signs)).map(Span::fieldwise),
            Err(FromValueError::Invalid(
                "the interval mixes positive and negative parts, which a `jiff::Span` cannot hold"
                    .to_owned()
            ))
        );
    }

    #[test]
    fn an_interval_outside_the_range_of_a_span_is_invalid() {
        // Postgres 17's `infinity` interval.
        let infinity = Interval {
            months: i32::MAX,
            days: i32::MAX,
            microseconds: i64::MAX,
        };
        let too_many_hours = Interval {
            months: 0,
            days: 0,
            microseconds: i64::MAX,
        };
        for value in [infinity, too_many_hours] {
            let error = Span::from_value(ValueRef::Interval(value)).unwrap_err();
            assert!(
                matches!(error, FromValueError::Invalid(_)),
                "{value:?}: {error:?}"
            );
        }
    }

    #[test]
    fn a_span_reads_only_interval_columns() {
        assert_eq!(
            Span::from_value(ValueRef::Time(0)).map(Span::fieldwise),
            Err(FromValueError::WrongType {
                expected: "interval",
                found: "time without time zone"
            })
        );
    }
}
