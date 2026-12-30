//! `interval` columns on Postgres, read and written as
//! `mizzle::Interval` and as `jiff::Span`. Setup and isolation are
//! described in `common/mod.rs`.

mod common;

use common::{assert_postgres_error, connect, decode_error};
use jiff::{Span, ToSpan};
use mizzle::prelude::*;
use mizzle::{FromValueError, Interval};

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "rentals")]
struct Rental {
    id: i32,
    length: Interval,
    grace: Option<Interval>,
}

const CREATE_RENTALS: &str = "create temporary table rentals (
    id integer primary key,
    length interval not null,
    grace interval
);";

/// `1 year 2 mons 3 days 04:05:06.007008`.
const MIXED: Interval = Interval {
    months: 14,
    days: 3,
    microseconds: 14_706_007_008,
};

fn days(days: i32) -> Interval {
    Interval {
        days,
        ..Interval::default()
    }
}

#[tokio::test]
async fn interval_values_round_trip() {
    let db = connect(CREATE_RENTALS).await;
    let rows = [
        Rental {
            id: 1,
            length: MIXED,
            grace: None,
        },
        Rental {
            id: 2,
            // `1 mon -1 days -00:00:01`: the parts keep their own signs.
            length: Interval {
                months: 1,
                days: -1,
                microseconds: -1_000_000,
            },
            grace: Some(Interval::default()),
        },
    ];

    let inserted = db.insert(rentals).values(&rows).returning().await.unwrap();
    let selected = db.select(()).from(rentals).all().await.unwrap();

    assert_eq!(inserted, rows);
    assert_eq!(selected, rows);
}

#[tokio::test]
async fn postgres_prints_the_parts_it_was_given() {
    let db = connect(CREATE_RENTALS).await;
    let rental = Rental {
        id: 1,
        length: MIXED,
        // all-types.ts:336 stores `-2 mons`.
        grace: Some(Interval {
            months: -2,
            ..Interval::default()
        }),
    };
    db.insert(rentals).values(&rental).await.unwrap();

    let text: Vec<(String,)> = db
        .query_raw("select concat_ws(' | ', length, grace) from rentals", &[])
        .await
        .unwrap();

    assert_eq!(
        text,
        [("1 year 2 mons 3 days 04:05:06.007008 | -2 mons".to_owned(),)]
    );
}

#[tokio::test]
async fn interval_literals_read_as_their_parts() {
    let db = connect(&format!(
        "{CREATE_RENTALS}
         insert into rentals values
            (1, '1 year 2 months 3 days 4 hours 5 minutes 6.007008 seconds', '-2 mons'),
            (2, '36 hours', 'infinity');"
    ))
    .await;

    let rows = db.select(()).from(rentals).all().await.unwrap();

    assert_eq!(rows[0].length, MIXED);
    // Postgres keeps hours apart from days.
    assert_eq!(
        rows[1].length,
        Interval {
            microseconds: 36 * 3_600_000_000,
            ..Interval::default()
        }
    );
    // Postgres 17's `infinity` sets every part to its largest value.
    assert_eq!(
        rows[1].grace,
        Some(Interval {
            months: i32::MAX,
            days: i32::MAX,
            microseconds: i64::MAX,
        })
    );
}

#[tokio::test]
async fn interval_columns_compare_with_values() {
    let db = connect(CREATE_RENTALS).await;
    let short = Rental {
        id: 1,
        length: days(29),
        grace: None,
    };
    let long = Rental {
        id: 2,
        length: MIXED,
        grace: None,
    };
    db.insert(rentals)
        .values(&[short.clone(), long.clone()])
        .await
        .unwrap();

    // Postgres compares a month as 30 days.
    let month = Interval {
        months: 1,
        ..Interval::default()
    };
    let rows = db
        .select(())
        .from(rentals)
        .where_(gt(rentals.length, month))
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [long]);
}

#[derive(Debug, Table)]
#[table(name = "users_391")]
struct User391 {
    id: i32,
    name: String,
    created_at: jiff::Timestamp,
}

// The query of common-pt1.ts:1316 without `prepare`. The ported case is in
// `common_pt1.rs`.
#[tokio::test]
async fn an_interval_parameter_shifts_a_timestamp() {
    let db = connect(
        "create temporary table users_391 (
            id serial primary key,
            name text not null,
            created_at timestamptz not null default now()
        );
        insert into users_391 (name) values ('John');",
    )
    .await;

    let older_than = |window: Interval| {
        db.select(()).from(users_391).where_(lt(
            users_391.created_at,
            sql!("now() - {}::interval", window),
        ))
    };

    assert!(older_than(days(40)).all().await.unwrap().is_empty());
    assert_eq!(older_than(days(-1)).all().await.unwrap().len(), 1);
}

#[tokio::test]
async fn spans_round_trip_in_the_units_postgres_prints() {
    let db = connect(CREATE_RENTALS).await;
    let written = 1
        .year()
        .months(2)
        .weeks(1)
        .days(3)
        .hours(4)
        .minutes(65)
        .milliseconds(6_007)
        .microseconds(8);

    let read: Vec<(Span,)> = db
        .query_raw("select $1::interval", &[(&written.into_value()).into()])
        .await
        .unwrap();

    let expected = 1
        .year()
        .months(2)
        .days(10)
        .hours(5)
        .minutes(5)
        .seconds(6)
        .milliseconds(7)
        .microseconds(8);
    assert_eq!(read[0].0.fieldwise(), expected);
}

#[tokio::test]
async fn an_interval_with_parts_of_both_signs_is_a_span_decode_error() {
    let db = connect("").await;

    let error = db
        .query_raw::<(Span,)>("select interval '1 mon -1 day' as length", &[])
        .await
        .unwrap_err();

    let error = decode_error(error);
    assert_eq!(error.column(), "length");
    assert!(matches!(error.reason(), FromValueError::Invalid(_)));
}

#[tokio::test]
async fn an_interval_parameter_for_a_text_column_is_a_postgres_error() {
    let db = connect("create temporary table notes (body text);").await;

    let error = db
        .query_raw::<(String,)>(
            "select body from notes where body = $1",
            &[(&days(1).into_value()).into()],
        )
        .await
        .unwrap_err();

    assert_postgres_error(
        error,
        "cannot bind a `interval` value to a parameter of Postgres type `text`",
    );
}
