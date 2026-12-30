//! `timetz` values without a database.

use mizzle::prelude::*;
use mizzle::{FromValue, FromValueError, IntoValue, TimeTz, ValueRef};

/// `12:00:00.5-02`
const NOON_IN_THE_WEST: TimeTz = TimeTz {
    microseconds: 43_200_500_000,
    offset_seconds: -7_200,
};

/// `23:59:59+05:30`
const NIGHT_IN_INDIA: TimeTz = TimeTz {
    microseconds: 86_399_000_000,
    offset_seconds: 19_800,
};

#[test]
fn a_timetz_keeps_its_time_and_offset() {
    assert_eq!(
        NOON_IN_THE_WEST.into_value(),
        Value::TimeTz(NOON_IN_THE_WEST)
    );
    assert_eq!(
        TimeTz::from_value(ValueRef::TimeTz(NOON_IN_THE_WEST)),
        Ok(NOON_IN_THE_WEST)
    );
}

#[test]
fn a_timetz_reads_only_its_own_type() {
    assert_eq!(
        TimeTz::from_value(ValueRef::Time(0)),
        Err(FromValueError::WrongType {
            expected: "time with time zone",
            found: "time without time zone"
        })
    );
    assert_eq!(
        ValueRef::TimeTz(NIGHT_IN_INDIA).type_name(),
        "time with time zone"
    );
    assert_eq!(
        TimeTz::from_value(ValueRef::Null),
        Err(FromValueError::UnexpectedNull)
    );
    assert_eq!(Option::<TimeTz>::from_value(ValueRef::Null), Ok(None));
}

#[test]
fn an_inlined_timetz_is_quoted_with_a_cast() {
    let (sql, params) = select((
        sql!(TimeTz, "{}", NOON_IN_THE_WEST).inline_params(),
        sql!(TimeTz, "{}", NIGHT_IN_INDIA).inline_params(),
        sql!(Vec<TimeTz>, "{}", vec![NIGHT_IN_INDIA]).inline_params(),
    ))
    .from(shifts)
    .to_sql();

    assert_eq!(
        sql,
        r#"select '12:00:00.5-02:00:00'::timetz, '23:59:59+05:30:00'::timetz, '{23:59:59+05:30:00}' from "shifts""#
    );
    assert_eq!(params, []);
}

#[derive(Table)]
#[table(name = "shifts")]
struct Shift {
    id: i32,
}

#[cfg(feature = "jiff")]
mod with_jiff {
    use super::{NIGHT_IN_INDIA, NOON_IN_THE_WEST};
    use jiff::civil::time;
    use jiff::tz::{Offset, offset};
    use mizzle::{FromValueError, TimeTz};

    #[test]
    fn a_timetz_converts_to_and_from_a_jiff_time_and_offset() {
        let noon = (time(12, 0, 0, 500_000_000), offset(-2));
        assert_eq!(TimeTz::from_jiff(noon.0, noon.1), NOON_IN_THE_WEST);
        assert_eq!(NOON_IN_THE_WEST.to_jiff(), Ok(noon));

        let night = (time(23, 59, 59, 0), Offset::from_seconds(19_800).unwrap());
        assert_eq!(TimeTz::from_jiff(night.0, night.1), NIGHT_IN_INDIA);
        assert_eq!(NIGHT_IN_INDIA.to_jiff(), Ok(night));
    }

    #[test]
    fn nanoseconds_are_dropped() {
        let last = TimeTz::from_jiff(time(23, 59, 59, 999_999_999), Offset::UTC);
        assert_eq!(last.microseconds, 86_399_999_999);
    }

    #[test]
    fn values_outside_jiff_are_errors() {
        // `timetz` allows `24:00:00`, jiff stops at `23:59:59.999999999`.
        let midnight_at_the_end = TimeTz {
            microseconds: 86_400_000_000,
            offset_seconds: 0,
        };
        let no_such_offset = TimeTz {
            microseconds: 0,
            offset_seconds: i32::MIN,
        };
        for value in [midnight_at_the_end, no_such_offset] {
            assert!(matches!(value.to_jiff(), Err(FromValueError::Invalid(_))));
        }
    }
}
