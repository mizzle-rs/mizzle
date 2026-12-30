//! A table created with the defaults of its columns fills a row with the values
//! that the attributes name. Setup and isolation are described in
//! `common/mod.rs`.

mod common;

use common::connect;
use jiff::Timestamp;
use jiff::civil::{Date, DateTime, Time, date, time};
use mizzle::prelude::*;
use mizzle::{Interval, Line, Numeric, Point, TimeTz};
use serde_json::json;
use uuid::Uuid;

#[expect(clippy::unwrap_used, reason = "a fixed text that parses")]
fn numeric(text: &str) -> Numeric {
    text.parse().unwrap()
}

const TAGS: [&str; 10] = [
    "", "a b", " a", "{c}", "d,e", "null", "it's", r"\", "\"", "#6ddf5b",
];

fn tags() -> Vec<String> {
    TAGS.map(str::to_owned).to_vec()
}

#[expect(clippy::unwrap_used, reason = "a fixed text that parses")]
fn instant() -> Timestamp {
    "2025-05-23T12:53:53.115Z".parse().unwrap()
}

const LOCAL_TIME: DateTime = date(2025, 5, 23).at(12, 53, 53, 115_000_000);

/// `create table` with the type and the default of every column.
#[expect(clippy::unwrap_used, reason = "every column has both")]
fn create_table<T: Table>(_table: T) -> String {
    let columns: Vec<_> = T::COLUMNS
        .iter()
        .map(|column| {
            let sql_type = column.sql_type.unwrap();
            let default = column.default_sql().unwrap();
            format!("\"{}\" {sql_type} default {default}", column.name)
        })
        .collect();
    format!(
        "create temporary table \"{}\" ({})",
        T::NAME,
        columns.join(", ")
    )
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "samples")]
struct Sample {
    #[column(default = true)]
    flag: bool,
    #[column(default = i16::MIN)]
    small: i16,
    #[column(default = -10)]
    int: i32,
    #[column(default = i64::MIN)]
    big: i64,
    #[column(default = f32::MAX)]
    single: f32,
    #[column(default = 5e-324)]
    double: f64,
    #[column(default = f64::NEG_INFINITY)]
    infinite: f64,
    #[column(default = r#"mo''",\`}{od"#)]
    text: String,
    #[column(default = vec![0, 0x27, 0x5c, 0xff])]
    bytes: Vec<u8>,
    #[column(default = numeric("-123.10"))]
    amount: Numeric,
    #[column(default = Interval { months: 1, days: -2, microseconds: 3 })]
    duration: Interval,
    #[column(default = TimeTz { microseconds: 4, offset_seconds: 7_200 })]
    opens: TimeTz,
    #[column(default = Point { x: 1.0, y: -2.5 })]
    point: Point,
    #[column(default = Line { a: 1.0, b: 2.0, c: 3.0 })]
    line: Line,
    #[column(default = instant())]
    created_at: Timestamp,
    #[column(default = LOCAL_TIME)]
    local_time: DateTime,
    #[column(default = LOCAL_TIME.date())]
    day: Date,
    #[column(default = time(15, 50, 33, 0))]
    clock: Time,
    #[column(default = Uuid::from_u128(1))]
    id: Uuid,
    #[column(default = json!({ "key": r#"mo''",\`}{od"# }))]
    data: serde_json::Value,
    #[column(default = None)]
    note: Option<String>,
    #[column(default = tags())]
    tags: Vec<String>,
    #[column(default = vec![vec![]])]
    empty_grid: Vec<Vec<i32>>,
    #[column(default = vec![vec![true], vec![false]])]
    flags: Vec<Vec<bool>>,
    #[column(default = vec![instant()])]
    instants: Vec<Timestamp>,
    #[column(default = vec![time(15, 50, 33, 0)])]
    clocks: Vec<Time>,
    #[column(default = vec![json!({ "key": "val'ue" })])]
    documents: Vec<serde_json::Value>,
    #[column(default = sql!("repeat({}, {})", r"it's \", 2))]
    repeated: String,
}

#[tokio::test]
async fn a_row_of_defaults_has_the_values_of_the_attributes() {
    let db = connect(&create_table(samples)).await;

    let row = PartialRow::new(samples);
    let sample = db.insert(samples).values(&row).returning().one().await;

    assert_eq!(
        sample.unwrap(),
        Sample {
            flag: true,
            small: i16::MIN,
            int: -10,
            big: i64::MIN,
            single: f32::MAX,
            double: 5e-324,
            infinite: f64::NEG_INFINITY,
            text: r#"mo''",\`}{od"#.to_owned(),
            bytes: vec![0, 0x27, 0x5c, 0xff],
            amount: numeric("-123.10"),
            duration: Interval {
                months: 1,
                days: -2,
                microseconds: 3,
            },
            opens: TimeTz {
                microseconds: 4,
                offset_seconds: 7_200,
            },
            point: Point { x: 1.0, y: -2.5 },
            line: Line {
                a: 1.0,
                b: 2.0,
                c: 3.0,
            },
            created_at: instant(),
            local_time: LOCAL_TIME,
            day: LOCAL_TIME.date(),
            clock: time(15, 50, 33, 0),
            id: Uuid::from_u128(1),
            data: json!({ "key": r#"mo''",\`}{od"# }),
            note: None,
            tags: tags(),
            // Postgres has one empty array for every number of dimensions.
            empty_grid: vec![],
            flags: vec![vec![true], vec![false]],
            instants: vec![instant()],
            clocks: vec![time(15, 50, 33, 0)],
            documents: vec![json!({ "key": "val'ue" })],
            repeated: r"it's \it's \".to_owned(),
        }
    );
}
