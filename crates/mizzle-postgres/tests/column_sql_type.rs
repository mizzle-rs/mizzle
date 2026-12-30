//! A table created from the SQL types of its columns stores the struct it was
//! derived from. Setup and isolation are described in `common/mod.rs`.

mod common;

use common::connect;
use jiff::civil::{date, time};
use mizzle::prelude::*;
use mizzle::{Interval, Line, Numeric, Point, TimeTz};
use uuid::Uuid;

/// Every Rust type that has a Postgres type of its own.
#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "samples")]
struct Sample {
    flag: bool,
    small: i16,
    int: i32,
    big: i64,
    single: f32,
    double: f64,
    text: String,
    bytes: Vec<u8>,
    amount: Numeric,
    duration: Interval,
    opens: TimeTz,
    point: Point,
    line: Line,
    created_at: jiff::Timestamp,
    local_time: jiff::civil::DateTime,
    day: jiff::civil::Date,
    clock: jiff::civil::Time,
    id: Uuid,
    data: serde_json::Value,
    note: Option<String>,
    tags: Vec<String>,
    grid: Vec<Vec<i32>>,
    #[column(sql_type = "varchar(10)[]")]
    codes: Vec<String>,
}

#[tokio::test]
async fn a_table_created_from_the_sql_types_stores_every_field() {
    let columns: Vec<_> = <SampleTable>::COLUMNS
        .iter()
        .map(|column| {
            let sql_type = column.sql_type.unwrap();
            let not_null = if column.not_null { " not null" } else { "" };
            format!("\"{}\" {sql_type}{not_null}", column.name)
        })
        .collect();
    let create = format!("create temporary table samples ({})", columns.join(", "));
    let db = connect(&create).await;

    let sample = Sample {
        flag: true,
        small: 1,
        int: 2,
        big: 3,
        single: 0.5,
        double: 0.25,
        text: "text".to_owned(),
        bytes: vec![1, 2],
        amount: "12.50".parse().unwrap(),
        duration: Interval {
            months: 1,
            days: 2,
            microseconds: 3,
        },
        opens: TimeTz {
            microseconds: 4,
            offset_seconds: 7_200,
        },
        point: Point { x: 1.0, y: 2.0 },
        line: Line {
            a: 1.0,
            b: 2.0,
            c: 3.0,
        },
        created_at: "2026-12-24T10:00:00Z".parse().unwrap(),
        local_time: date(2026, 12, 24).at(10, 0, 0, 0),
        day: date(2026, 12, 24),
        clock: time(10, 0, 0, 0),
        id: Uuid::from_u128(1),
        data: serde_json::json!({ "a": 1 }),
        note: None,
        tags: vec!["a".to_owned()],
        grid: vec![vec![1, 2], vec![3, 4]],
        codes: vec!["b".to_owned()],
    };
    db.insert(samples).values(&sample).await.unwrap();

    let rows = db.select(()).from(samples).all().await.unwrap();
    assert_eq!(rows, [sample]);
}
