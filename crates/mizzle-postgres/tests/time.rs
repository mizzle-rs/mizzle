//! `timestamptz`, `timestamp`, `date` and `time` columns on Postgres, read
//! and written as jiff types (decision #32). Setup and isolation are
//! described in `common/mod.rs`.

mod common;

use common::{assert_postgres_error, connect, decode_error};
use jiff::Timestamp;
use jiff::civil::{Date, DateTime, Time, date, datetime, time};
use mizzle::FromValueError;
use mizzle::prelude::*;

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "events")]
struct Event {
    id: i32,
    at: Timestamp,
    local_at: DateTime,
    day: Date,
    starts: Time,
    ends: Option<Time>,
}

const CREATE_EVENTS: &str = "create temporary table events (
    id integer primary key,
    at timestamptz not null,
    local_at timestamp not null,
    day date not null,
    starts time not null,
    ends time
);";

/// One event, with sub-millisecond parts in every time value.
#[expect(clippy::unwrap_used, reason = "a fixed literal that parses")]
fn launch() -> Event {
    Event {
        id: 1,
        at: "2022-01-01T10:00:00.123456Z".parse().unwrap(),
        local_at: datetime(2022, 1, 1, 12, 0, 0, 123_456_000),
        day: date(2025, 12, 10),
        starts: time(13, 45, 30, 250_000),
        ends: None,
    }
}

#[tokio::test]
async fn time_values_round_trip_with_microsecond_precision() {
    let db = connect(CREATE_EVENTS).await;

    let inserted = db
        .insert(events)
        .values(&launch())
        .returning()
        .await
        .unwrap();
    let selected = db.select(()).from(events).all().await.unwrap();

    assert_eq!(inserted, [launch()]);
    assert_eq!(selected, [launch()]);
}

#[tokio::test]
async fn postgres_reads_the_values_as_the_same_instants_and_dates() {
    let db = connect(CREATE_EVENTS).await;
    db.insert(events).values(&launch()).await.unwrap();

    let text: Vec<(String,)> = db
        .query_raw(
            "select concat_ws(' | ', at at time zone 'UTC', local_at, day, starts) from events",
            &[],
        )
        .await
        .unwrap();

    assert_eq!(
        text,
        [(
            "2022-01-01 10:00:00.123456 | 2022-01-01 12:00:00.123456 | 2025-12-10 | 13:45:30.00025"
                .to_owned(),
        )]
    );
}

#[tokio::test]
async fn a_timestamptz_literal_with_an_offset_reads_as_its_instant() {
    // Values from `time zones are preserved`, common-pt2.ts:3815.
    let db = connect(&format!(
        "{CREATE_EVENTS}
         insert into events values
            (1, '2022-01-01 12:00:00.123456+02', '2022-01-01 12:00:00', '2022-01-01', '12:00:00.5', null);"
    ))
    .await;

    let rows = db.select(()).from(events).all().await.unwrap();

    let expected: Timestamp = "2022-01-01T10:00:00.123456Z".parse().unwrap();
    assert_eq!(rows[0].at, expected);
    assert_eq!(rows[0].starts, time(12, 0, 0, 500_000_000));
}

#[tokio::test]
async fn the_session_time_zone_does_not_change_a_timestamptz() {
    // Binary values carry UTC microseconds, so `set time zone` only changes
    // how Postgres prints them.
    let db = connect(&format!("{CREATE_EVENTS} set time zone '-10';")).await;

    db.insert(events).values(&launch()).await.unwrap();
    let rows = db.select(()).from(events).all().await.unwrap();

    assert_eq!(rows, [launch()]);
}

#[tokio::test]
async fn time_columns_compare_with_values_and_columns() {
    let db = connect(CREATE_EVENTS).await;
    let later = Event {
        id: 2,
        at: "2022-06-01T05:00:00Z".parse().unwrap(),
        day: date(2026, 1, 1),
        ..launch()
    };
    db.insert(events)
        .values(&[launch(), later.clone()])
        .await
        .unwrap();

    let after: Timestamp = "2022-01-01T10:00:00.123457Z".parse().unwrap();
    let rows = db
        .select(())
        .from(events)
        .where_(and([
            gt(events.at, after),
            gte(events.day, date(2025, 12, 11)),
        ]))
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [later]);
}

#[tokio::test]
async fn infinity_is_a_decode_error() {
    let db = connect(
        "create temporary table deadlines (at timestamptz not null);
         insert into deadlines values ('infinity');",
    )
    .await;

    let error = db
        .query_raw::<(Timestamp,)>("select at from deadlines", &[])
        .await
        .unwrap_err();

    let error = decode_error(error);
    assert_eq!(error.column(), "at");
    assert!(matches!(error.reason(), FromValueError::Invalid(_)));
}

#[tokio::test]
async fn a_time_parameter_of_another_time_type_is_a_postgres_error() {
    // A `timestamptz` value bound to a `timestamp` column, through a raw query.
    let db = connect(CREATE_EVENTS).await;
    let at: Timestamp = "2022-01-01T10:00:00Z".parse().unwrap();

    let error = db
        .query_raw::<(i32,)>(
            "select id from events where local_at = $1",
            &[(&at.into_value()).into()],
        )
        .await
        .unwrap_err();

    assert_postgres_error(
        error,
        "cannot bind a `timestamptz` value to a parameter of Postgres type `timestamp`",
    );
}
