//! A second migration of the same columns is empty, ported from Drizzle's
//! `drizzle-kit/tests/postgres/pg-columns.test.ts`. The SQL of each type and default is in
//! `pg_defaults.rs`.

#![expect(clippy::unwrap_used, reason = "the helpers of a test fail it loudly")]

mod migration;

use jiff::Timestamp;
use jiff::civil::{Date, Time, date, time};
use migration::{create, snapshot};
use mizzle::prelude::*;
use mizzle::{Interval, Numeric, Schema};
use mizzle_kit::Snapshot;
use serde_json::{Value as Json, json};
use uuid::Uuid;

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "my_enum")]
enum MyEnum {
    A,
    B,
    C,
}

fn numeric(text: &str) -> Numeric {
    text.parse().unwrap()
}

fn numerics(texts: [&str; 2]) -> Vec<Numeric> {
    texts.map(numeric).to_vec()
}

fn texts(texts: [&str; 2]) -> Vec<String> {
    texts.map(str::to_owned).to_vec()
}

fn instant() -> Timestamp {
    "2025-05-23T12:53:53.115Z".parse().unwrap()
}

fn uuid(last_digit: u128) -> Uuid {
    Uuid::from_u128(0xa0ee_bc99_9c0b_4ef8_bb6d_6bb9_bd38_0a10 + last_digit)
}

const fn one_day_and(hours: i64) -> Interval {
    Interval {
        months: 0,
        days: 1,
        microseconds: hours * 3_600_000_000,
    }
}

/// Postgres creates the columns, and the next migration of the same schema is empty, also
/// after the snapshot was written to a file.
async fn assert_no_difference(schema: &Schema) {
    create(schema).await;

    let file = snapshot(schema).to_json().unwrap();
    let previous = Snapshot::from_json(&file).unwrap();
    assert_eq!(
        snapshot(schema).statements_since(&previous),
        Vec::<String>::new()
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:1138, without the network types, which are out
// of scope
#[tokio::test]
async fn no_diff_for_all_column_types() {
    #[derive(Table)]
    #[table(name = "columns")]
    struct Columns {
        #[column(name = "my_enum", default = Some(MyEnum::A))]
        an_enum: Option<MyEnum>,
        #[column(default = Some(10))]
        smallint: Option<i16>,
        #[column(default = Some(10))]
        integer: Option<i32>,
        #[column(default = Some(numeric("99.9")))]
        numeric: Option<Numeric>,
        #[column(sql_type = "numeric(3, 1)", default = Some(numeric("99.9")))]
        numeric1: Option<Numeric>,
        #[column(sql_type = "numeric(1, 1)", default = Some(numeric("99.9")))]
        numeric2: Option<Numeric>,
        #[column(sql_type = "numeric(78)", default = Some(numeric("999")))]
        numeric3: Option<Numeric>,
        #[column(default = Some(100))]
        bigint: Option<i64>,
        #[column(default = Some(true))]
        boolean: Option<bool>,
        #[column(default = Some("abc".to_owned()))]
        text: Option<String>,
        #[column(default = sql!("gen_random_uuid()"))]
        text1: Option<String>,
        #[column(default = Some("``".to_owned()))]
        text2: Option<String>,
        #[column(default = Some("".to_owned()))]
        text3: Option<String>,
        #[column(sql_type = "varchar(25)", default = Some("abc".to_owned()))]
        varchar: Option<String>,
        #[column(sql_type = "varchar(25)", default = Some("".to_owned()))]
        varchar1: Option<String>,
        #[column(sql_type = "varchar(25)", default = Some("``".to_owned()))]
        varchar2: Option<String>,
        #[column(sql_type = "char(3)", default = Some("abc".to_owned()))]
        char: Option<String>,
        #[column(sql_type = "char(3)", default = Some("".to_owned()))]
        char1: Option<String>,
        #[column(sql_type = "char(3)", default = Some("``".to_owned()))]
        char2: Option<String>,
        #[column(sql_type = "serial")]
        serial: i32,
        #[column(sql_type = "bigserial")]
        bigserial: i64,
        #[column(sql_type = "smallserial")]
        smallserial: i16,
        #[column(default = Some(100.12))]
        double_precision: Option<f64>,
        #[column(default = Some(100.123))]
        real: Option<f32>,
        #[column(sql_type = "json", default = Some(json!({ "attr": "value" })))]
        json: Option<Json>,
        #[column(sql_type = "json", default = Some(json!({ "b": 2, "a": 1 })))]
        json1: Option<Json>,
        #[column(default = Some(json!({ "attr": "value" })))]
        jsonb: Option<Json>,
        #[column(default = sql!("jsonb_build_object()"))]
        jsonb1: Option<Json>,
        #[column(default = Some(json!({})))]
        jsonb2: Option<Json>,
        #[column(default = Some(json!({ "b": 2, "a": 1 })))]
        jsonb3: Option<Json>,
        #[column(default = Some(time(0, 0, 0, 0)))]
        time1: Option<Time>,
        #[column(default = sql!("now()"))]
        time2: Option<Time>,
        #[column(sql_type = "timestamp(6) with time zone", default = Some(instant()))]
        timestamp1: Option<Timestamp>,
        #[column(sql_type = "timestamp(6) with time zone", default = sql!("now()"))]
        timestamp2: Option<Timestamp>,
        #[column(
            sql_type = "timestamp(6) with time zone",
            default = sql!("timezone('utc'::text, now())")
        )]
        timestamp3: Option<Timestamp>,
        #[column(default = Some(date(2024, 1, 1)))]
        date1: Option<Date>,
        #[column(default = sql!("now()"))]
        date2: Option<Date>,
        #[column(default = sql!("CURRENT_TIMESTAMP"))]
        date3: Option<Date>,
        #[column(default = Some(uuid(1)))]
        uuid1: Option<Uuid>,
        #[column(default = sql!("gen_random_uuid()"))]
        uuid2: Option<Uuid>,
        #[column(default = Some(one_day_and(1)))]
        interval: Option<Interval>,
    }

    assert_no_difference(&Schema::new().table(columns)).await;
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:1203, without the network types, which are out
// of scope
#[tokio::test]
async fn no_diff_for_all_column_array_types() {
    #[derive(Table)]
    #[table(name = "columns")]
    struct Columns {
        #[column(default = Some(vec![]))]
        enums: Option<Vec<MyEnum>>,
        #[column(default = Some(vec![MyEnum::A, MyEnum::B]))]
        enums1: Option<Vec<MyEnum>>,
        #[column(default = Some(vec![]))]
        smallint: Option<Vec<i16>>,
        #[column(default = Some(vec![10, 20]))]
        smallint1: Option<Vec<i16>>,
        #[column(default = Some(vec![]))]
        integer: Option<Vec<i32>>,
        #[column(default = Some(vec![10, 20]))]
        integer1: Option<Vec<i32>>,
        #[column(sql_type = "numeric(3, 1)[]", default = Some(vec![]))]
        numeric: Option<Vec<Numeric>>,
        #[column(sql_type = "numeric(3, 1)[]", default = Some(numerics(["99.9", "88.8"])))]
        numeric1: Option<Vec<Numeric>>,
        #[column(default = Some(vec![]))]
        bigint: Option<Vec<i64>>,
        #[column(default = Some(vec![100, 200]))]
        bigint1: Option<Vec<i64>>,
        #[column(default = Some(vec![]))]
        boolean: Option<Vec<bool>>,
        #[column(default = Some(vec![true, false]))]
        boolean1: Option<Vec<bool>>,
        #[column(default = Some(vec![]))]
        text: Option<Vec<String>>,
        #[column(default = Some(texts(["abc", "def"])))]
        text1: Option<Vec<String>>,
        #[column(sql_type = "varchar(25)[]", default = Some(vec![]))]
        varchar: Option<Vec<String>>,
        #[column(sql_type = "varchar(25)[]", default = Some(texts(["abc", "def"])))]
        varchar1: Option<Vec<String>>,
        #[column(sql_type = "char(3)[]", default = Some(vec![]))]
        char: Option<Vec<String>>,
        #[column(sql_type = "char(3)[]", default = Some(texts(["abc", "def"])))]
        char1: Option<Vec<String>>,
        #[column(default = Some(vec![]))]
        double_precision: Option<Vec<f64>>,
        #[column(default = Some(vec![100.0, 200.0]))]
        double_precision1: Option<Vec<f64>>,
        #[column(default = Some(vec![]))]
        real: Option<Vec<f32>>,
        #[column(default = Some(vec![100.0, 200.0]))]
        real1: Option<Vec<f32>>,
        #[column(sql_type = "json[]", default = Some(vec![]))]
        json: Option<Vec<Json>>,
        #[column(
            sql_type = "json[]",
            default = Some(vec![json!({ "attr": "value1" }), json!({ "attr": "value2" })])
        )]
        json1: Option<Vec<Json>>,
        #[column(default = Some(vec![]))]
        jsonb: Option<Vec<Json>>,
        #[column(default = sql!("'{{}}'"))]
        jsonb1: Option<Vec<Json>>,
        #[column(default = Some(vec![]))]
        time: Option<Vec<Time>>,
        #[column(default = Some(vec![time(0, 0, 0, 0), time(1, 0, 0, 0)]))]
        time1: Option<Vec<Time>>,
        #[column(sql_type = "timestamp(6) with time zone[]", default = Some(vec![]))]
        timestamp: Option<Vec<Timestamp>>,
        #[column(
            sql_type = "timestamp(6) with time zone[]",
            default = Some(vec![instant(), instant()])
        )]
        timestamp1: Option<Vec<Timestamp>>,
        #[column(default = Some(vec![]))]
        date: Option<Vec<Date>>,
        #[column(default = Some(vec![date(2024, 1, 1), date(2024, 1, 2)]))]
        date1: Option<Vec<Date>>,
        #[column(default = Some(vec![]))]
        uuid: Option<Vec<Uuid>>,
        #[column(default = Some(vec![uuid(1), uuid(2)]))]
        uuid1: Option<Vec<Uuid>>,
        #[column(default = Some(vec![]))]
        interval: Option<Vec<Interval>>,
        #[column(default = Some(vec![one_day_and(1), one_day_and(2)]))]
        interval1: Option<Vec<Interval>>,
    }

    assert_no_difference(&Schema::new().table(columns)).await;
}
