//! `timetz` columns on Postgres. Setup and isolation are described in
//! `common/mod.rs`.

mod common;

use common::{assert_postgres_error, connect};
use jiff::civil::time;
use jiff::tz::offset;
use mizzle::TimeTz;
use mizzle::prelude::*;

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "shifts")]
struct Shift {
    id: i32,
    starts: TimeTz,
    ends: Option<TimeTz>,
    breaks: Vec<Option<TimeTz>>,
}

const CREATE_SHIFTS: &str = "create temporary table shifts (
    id integer primary key,
    starts timetz not null,
    ends timetz,
    breaks timetz[] not null
);";

fn shift(id: i32, starts: TimeTz) -> Shift {
    Shift {
        id,
        starts,
        ends: None,
        breaks: vec![],
    }
}

/// `hour:00`, `offset_hours` ahead of UTC.
fn full_hour(hour: i8, offset_hours: i8) -> TimeTz {
    TimeTz::from_jiff(time(hour, 0, 0, 0), offset(offset_hours))
}

/// The largest offset that Postgres stores, 15:59:59.
const MAX_OFFSET: i32 = 57_599;

#[tokio::test]
async fn timetz_values_round_trip() {
    let db = connect(CREATE_SHIFTS).await;
    let first = TimeTz {
        microseconds: 0,
        offset_seconds: MAX_OFFSET,
    };
    let last = TimeTz {
        microseconds: 86_400_000_000,
        offset_seconds: -MAX_OFFSET,
    };
    let rows = [
        Shift {
            ends: Some(last),
            breaks: vec![Some(full_hour(12, -2)), None],
            ..shift(1, first)
        },
        shift(2, full_hour(8, 0)),
    ];

    let inserted = db.insert(shifts).values(&rows).returning().await.unwrap();
    let selected = db.select(()).from(shifts).all().await.unwrap();

    assert_eq!(inserted, rows);
    assert_eq!(selected, rows);
}

#[tokio::test]
async fn postgres_reads_the_offset_with_the_same_sign() {
    let db = connect("").await;

    let text: (String, String) = db
        .execute(sql!(
            "select {}::timetz::text, {}::timetz::text",
            full_hour(9, 2),
            full_hour(9, -5)
        ))
        .rows()
        .one()
        .await
        .unwrap();

    assert_eq!(text, ("09:00:00+02".to_owned(), "09:00:00-05".to_owned()));
}

// The doc of `TimeTz` promises these three.
#[tokio::test]
async fn timetz_values_sort_by_their_moment_and_are_equal_only_with_the_same_offset() {
    let db = connect(CREATE_SHIFTS).await;
    let noon_utc = shift(1, full_hour(12, 0));
    let noon_utc_in_warsaw = shift(2, full_hour(14, 2));
    let earlier_in_tokyo = shift(3, full_hour(20, 9));
    db.insert(shifts)
        .values(&[
            noon_utc.clone(),
            noon_utc_in_warsaw.clone(),
            earlier_in_tokyo.clone(),
        ])
        .await
        .unwrap();

    let first = db
        .select(())
        .from(shifts)
        .order_by(shifts.starts)
        .limit(1)
        .one()
        .await
        .unwrap();
    assert_eq!(first, earlier_in_tokyo);

    let equal = db
        .select(())
        .from(shifts)
        .where_(eq(shifts.starts, noon_utc.starts))
        .all()
        .await
        .unwrap();
    assert_eq!(equal, std::slice::from_ref(&noon_utc));

    let same_moment = db
        .select(())
        .from(shifts)
        .where_(sql!(
            "{} at time zone 'UTC' = {}",
            shifts.starts,
            noon_utc.starts
        ))
        .order_by(shifts.id)
        .all()
        .await
        .unwrap();
    assert_eq!(same_moment, [noon_utc, noon_utc_in_warsaw]);
}

#[tokio::test]
async fn an_offset_of_sixteen_hours_is_a_postgres_error() {
    let db = connect(CREATE_SHIFTS).await;

    for offset_seconds in [MAX_OFFSET + 1, -MAX_OFFSET - 1, i32::MIN, i32::MAX] {
        let row = shift(
            1,
            TimeTz {
                microseconds: 0,
                offset_seconds,
            },
        );
        let error = db.insert(shifts).values(&row).await.unwrap_err();

        assert_postgres_error(error, "time zone displacement out of range");
    }
}
