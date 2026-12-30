//! Cases ported from Drizzle's `integration-tests/tests/pg/all-types.ts`, which
//! `common-pt2.ts` runs: every column type, its smallest and largest values,
//! `union all` between types, and arrays that are empty or hold `NULL`. Where
//! Drizzle also reads the rows with a relational query, they are read from one
//! `record[]` here (`one_list_of_rows/`). Setup and isolation are described in
//! `common/mod.rs`.

mod common;
mod one_list_of_rows;

use std::fmt::Debug;

use common::connect;
use jiff::Timestamp;
use jiff::civil::{Date, DateTime, Time, date, datetime, time};
use jiff::tz::TimeZone;
use mizzle::prelude::*;
use mizzle::{Interval, Line, Numeric, Point};
use mizzle_postgres::{Database, Error};
use one_list_of_rows::read_as_one_list;
use serde_json::json;
use uuid::Uuid;

/// Drizzle's enum `en_48`.
#[derive(Debug, Clone, PartialEq, IntoValue, FromValue)]
enum En48 {
    #[mizzle(label = "enVal1")]
    EnVal1,
    #[mizzle(label = "enVal2")]
    EnVal2,
}

/// Drizzle's `makeAllTypesColumns` (`integration-tests/tests/pg/all-types.ts:61`)
/// without the network types, which are out of scope. Drizzle also has a
/// column for each `mode` of a type, such as `bigintnum` and `bigintstr`. A
/// type has one Rust form here, so it has one column.
#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "all_types_48", ident = all_types_48)]
struct AllTypes48 {
    serial: i32,
    bigserial: i64,
    int: i32,
    bigint: i64,
    bool: bool,
    bytea: Vec<u8>,
    char: String,
    date: Date,
    double: f64,
    #[column(name = "enum")]
    en: En48,
    interval: Interval,
    json: serde_json::Value,
    jsonb: serde_json::Value,
    json1: serde_json::Value,
    jsonb1: serde_json::Value,
    json2: serde_json::Value,
    jsonb2: serde_json::Value,
    json3: serde_json::Value,
    jsonb3: serde_json::Value,
    line: Line,
    numeric: Numeric,
    point: Point,
    real: f32,
    smallint: i16,
    smallserial: i16,
    text: String,
    time: Time,
    timestamp: DateTime,
    #[column(name = "timestampTz")]
    timestamp_tz: Timestamp,
    uuid: Uuid,
    varchar: String,
    arrint: Vec<i32>,
    arrbigint: Vec<i64>,
    arrbool: Vec<bool>,
    arrbytea: Vec<Vec<u8>>,
    mtxbytea: Vec<Vec<Vec<u8>>>,
    arrchar: Vec<String>,
    arrdate: Vec<Date>,
    arrdouble: Vec<f64>,
    arrenum: Vec<En48>,
    arrinterval: Vec<Interval>,
    arrjson: Vec<serde_json::Value>,
    arrjsonb: Vec<serde_json::Value>,
    arrjson1: Vec<serde_json::Value>,
    arrjsonb1: Vec<serde_json::Value>,
    arrjson2: Vec<serde_json::Value>,
    arrjsonb2: Vec<serde_json::Value>,
    arrjson3: Vec<serde_json::Value>,
    arrjsonb3: Vec<serde_json::Value>,
    arrline: Vec<Line>,
    arrnumeric: Vec<Numeric>,
    arrpoint: Vec<Point>,
    arrreal: Vec<f32>,
    arrsmallint: Vec<i16>,
    arrtext: Vec<String>,
    arrtime: Vec<Time>,
    arrtimestamp: Vec<DateTime>,
    #[column(name = "arrtimestampTz")]
    arrtimestamp_tz: Vec<Timestamp>,
    arruuid: Vec<Uuid>,
    arrvarchar: Vec<String>,
}

const CREATE_ALL_TYPES: &str = r#"
    create type pg_temp.en_48 as enum ('enVal1', 'enVal2');
    create temporary table all_types_48 (
        serial serial,
        bigserial bigserial,
        int integer,
        bigint bigint,
        bool boolean,
        bytea bytea,
        char char,
        date date,
        double double precision,
        enum pg_temp.en_48,
        interval interval,
        json json,
        jsonb jsonb,
        json1 json,
        jsonb1 jsonb,
        json2 json,
        jsonb2 jsonb,
        json3 json,
        jsonb3 jsonb,
        line line,
        "numeric" numeric,
        point point,
        "real" real,
        "smallint" smallint,
        smallserial smallserial,
        text text,
        "time" time,
        "timestamp" timestamp,
        "timestampTz" timestamptz,
        uuid uuid,
        "varchar" varchar,
        arrint integer[],
        arrbigint bigint[],
        arrbool boolean[],
        arrbytea bytea[],
        mtxbytea bytea[][],
        arrchar char[],
        arrdate date[],
        arrdouble double precision[],
        arrenum pg_temp.en_48[],
        arrinterval interval[],
        arrjson json[],
        arrjsonb jsonb[],
        arrjson1 json[],
        arrjsonb1 jsonb[],
        arrjson2 json[],
        arrjsonb2 jsonb[],
        arrjson3 json[],
        arrjsonb3 jsonb[],
        arrline line[],
        arrnumeric numeric[],
        arrpoint point[],
        arrreal real[],
        arrsmallint smallint[],
        arrtext text[],
        arrtime time[],
        arrtimestamp timestamp[],
        "arrtimestampTz" timestamptz[],
        arruuid uuid[],
        arrvarchar varchar[]
    );"#;

/// The columns of [`AllTypes48`] and [`NullElements`] with Drizzle's enum.
const ENUM_CASTS: [(&str, &str); 2] = [("enum", "text"), ("arrenum", "text[]")];

/// Drizzle's `allTypesData` (`integration-tests/tests/pg/all-types.ts:319`).
#[expect(clippy::unwrap_used, reason = "fixed literals that parse")]
fn all_types_data() -> AllTypes48 {
    let months = |months| Interval {
        months,
        ..Interval::default()
    };
    AllTypes48 {
        serial: 1,
        bigserial: 5_044_565_289_845_416_380,
        int: 621,
        bigint: 5_044_565_289_845_416_380,
        bool: true,
        bytea: b"BYTES".to_vec(),
        char: "c".to_owned(),
        date: date(2025, 3, 12),
        double: 15.353_256_891_242_18,
        en: En48::EnVal1,
        interval: months(-2),
        json: json!({ "str": "strval", "arr": ["str", 10] }),
        jsonb: json!({ "arr": ["strb", 11], "str": "strvalb" }),
        json1: json!([{ "key": "value", "num": 7 }, "v", "11", 5]),
        jsonb1: json!([{ "key": "value", "num": 8 }, "x", "10", 3]),
        json2: json!(5),
        jsonb2: json!(7),
        json3: json!("5"),
        jsonb3: json!("7"),
        line: Line {
            a: 1.0,
            b: 2.0,
            c: 3.0,
        },
        numeric: "5044565289845416380".parse().unwrap(),
        point: Point { x: 24.5, y: 49.6 },
        real: 1.048_596,
        smallint: 10,
        smallserial: 15,
        text: "TEXT STRING".to_owned(),
        time: time(13, 59, 28, 0),
        timestamp: datetime(2025, 3, 12, 1, 32, 41, 623_000_000),
        timestamp_tz: "2025-03-12 01:32:41.623+00".parse().unwrap(),
        uuid: "b77c9eef-8e28-4654-88a1-7221b46d2a1c".parse().unwrap(),
        varchar: "C4-".to_owned(),
        arrint: vec![621, -5],
        arrbigint: vec![5_044_565_289_845_416_380, i64::MIN],
        arrbool: vec![true, false],
        arrbytea: vec![b"BYTES".to_vec(), b"BYTES2".to_vec()],
        mtxbytea: vec![
            vec![b"BYTES".to_vec(), b"BYTES2".to_vec()],
            vec![b"OTHERBYTES".to_vec(), b"OTHERBYTES2".to_vec()],
        ],
        arrchar: vec!["c".to_owned(), "d".to_owned()],
        arrdate: vec![date(2025, 3, 12), date(1990, 1, 1)],
        arrdouble: vec![15.353_256_891_242_18, -0.5],
        arrenum: vec![En48::EnVal1, En48::EnVal2],
        // `-2 mons` and `1 year 2 mons`.
        arrinterval: vec![months(-2), months(14)],
        arrjson: vec![
            json!({ "str": "strval", "arr": ["str", 10] }),
            json!({ "other": [1, 2, 3] }),
        ],
        arrjsonb: vec![
            json!({ "arr": ["strb", 11], "str": "strvalb" }),
            json!({ "other": [4, 5, 6] }),
        ],
        arrjson1: vec![
            json!([{ "key": "value", "num": 7 }, "v", "11", 5]),
            json!(["second", 2]),
        ],
        arrjsonb1: vec![
            json!([{ "key": "value", "num": 8 }, "x", "10", 3]),
            json!(["secondb", 3]),
        ],
        arrjson2: vec![json!(5), json!(6)],
        arrjsonb2: vec![json!(7), json!(8)],
        arrjson3: vec![json!("5"), json!("6")],
        arrjsonb3: vec![json!("7"), json!("8")],
        arrline: vec![
            Line {
                a: 1.0,
                b: 2.0,
                c: 3.0,
            },
            Line {
                a: -4.0,
                b: 5.5,
                c: 6.0,
            },
        ],
        arrnumeric: vec![
            "5044565289845416380".parse().unwrap(),
            "-0.0001".parse().unwrap(),
        ],
        arrpoint: vec![Point { x: 24.5, y: 49.6 }, Point { x: -1.5, y: 0.0 }],
        arrreal: vec![1.048_596, -2.5],
        arrsmallint: vec![10, -20],
        arrtext: vec![
            "TEXT STRING".to_owned(),
            r#"with, comma and "quote" and \ backslash"#.to_owned(),
        ],
        arrtime: vec![time(13, 59, 28, 0), time(0, 0, 0, 0)],
        arrtimestamp: vec![
            datetime(2025, 3, 12, 1, 32, 41, 623_000_000),
            datetime(1990, 1, 1, 0, 0, 0, 0),
        ],
        arrtimestamp_tz: vec![
            "2025-03-12 01:32:41.623+00".parse().unwrap(),
            "1990-01-01 00:00:00+00".parse().unwrap(),
        ],
        arruuid: vec![
            "b77c9eef-8e28-4654-88a1-7221b46d2a1c".parse().unwrap(),
            Uuid::nil(),
        ],
        arrvarchar: vec!["C4-".to_owned(), "second".to_owned()],
    }
}

// integration-tests/tests/pg/common-pt2.ts:3803
#[tokio::test]
async fn all_types() {
    let db = connect(CREATE_ALL_TYPES).await;
    let row = all_types_data();

    db.insert(all_types_48).values(&row).await.unwrap();

    let raw_res = db.select(()).from(all_types_48).all().await.unwrap();
    assert_eq!(raw_res, [row]);
}

// integration-tests/tests/pg/common-pt2.ts:4000, its relational query
#[tokio::test]
async fn all_types_codecs() {
    let db = connect(CREATE_ALL_TYPES).await;
    let row = all_types_data();
    db.insert(all_types_48).values(&row).await.unwrap();

    let nested = read_as_one_list(&db, all_types_48, &ENUM_CASTS).await;

    assert_eq!(nested.unwrap(), [row]);
}

/// Drizzle's `withEmptyArrays(allTypesData)` (`all-types.ts:412`).
fn all_types_empty_arrays_data() -> AllTypes48 {
    AllTypes48 {
        arrint: vec![],
        arrbigint: vec![],
        arrbool: vec![],
        arrbytea: vec![],
        mtxbytea: vec![],
        arrchar: vec![],
        arrdate: vec![],
        arrdouble: vec![],
        arrenum: vec![],
        arrinterval: vec![],
        arrjson: vec![],
        arrjsonb: vec![],
        arrjson1: vec![],
        arrjsonb1: vec![],
        arrjson2: vec![],
        arrjsonb2: vec![],
        arrjson3: vec![],
        arrjsonb3: vec![],
        arrline: vec![],
        arrnumeric: vec![],
        arrpoint: vec![],
        arrreal: vec![],
        arrsmallint: vec![],
        arrtext: vec![],
        arrtime: vec![],
        arrtimestamp: vec![],
        arrtimestamp_tz: vec![],
        arruuid: vec![],
        arrvarchar: vec![],
        ..all_types_data()
    }
}

// integration-tests/tests/pg/common-pt2.ts:4000, `assertAllTypesEmptyArrays`
// (`all-types.ts:1293`)
#[tokio::test]
async fn all_types_codecs_empty_arrays() {
    let db = connect(CREATE_ALL_TYPES).await;
    let row = all_types_empty_arrays_data();

    db.insert(all_types_48).values(&row).await.unwrap();

    let rows = db.select(()).from(all_types_48).all().await.unwrap();
    assert_eq!(rows, std::slice::from_ref(&row));
    let nested = read_as_one_list(&db, all_types_48, &ENUM_CASTS).await;
    assert_eq!(nested.unwrap(), [row]);
}

/// One side of a union that reads as `T`, and the value it returns.
type Side<T> = (Expr<T, AllTypes48Table>, T);

/// Checks `left union all right`, in both orders, for each `left` in `widest`
/// and each `right` in `widest` or `narrower`. `T` is the type that Postgres
/// gives the union: the type of `widest`, to which it converts `narrower`. Two
/// columns of different types do not compile, so a `sql!` names `T`.
#[expect(clippy::unwrap_used, reason = "a failed query fails the test loudly")]
async fn assert_unions<T>(db: &Database, widest: Vec<Side<T>>, narrower: Vec<Side<T>>)
where
    T: FromValue + Clone + Debug + PartialEq + Send,
{
    let query = |side: &Side<T>| db.select((side.0.clone(),)).from(all_types_48);
    for left in &widest {
        for right in widest.iter().chain(&narrower) {
            for (first, second) in [(left, right), (right, left)] {
                let union = query(first).union_all(query(second));
                let (sql, _) = union.to_sql();
                let rows = union.all().await.unwrap();

                // `union all` keeps no order.
                assert_eq!(rows.len(), 2, "{sql}");
                for side in [first, second] {
                    assert!(rows.contains(&(side.1.clone(),)), "{sql}: {rows:?}");
                }
            }
        }
    }
}

/// The union of a column with itself.
async fn assert_self_union<T>(db: &Database, column: Expr<T, AllTypes48Table>, value: T)
where
    T: FromValue + Clone + Debug + PartialEq + Send,
{
    assert_unions(db, vec![(column, value)], vec![]).await;
}

// integration-tests/tests/pg/common-pt2.ts:4000, `assertAllTypesUnions`
// (`all-types.ts:423`), its numbers. Drizzle's columns with the mode
// `number` hold 2^53 - 1, the last integer that a double is sure to keep.
// Drizzle leaves out `real` with `bigint` and `numeric`, and so does this.
#[tokio::test]
async fn all_types_codecs_unions_of_numbers() {
    let db = connect(CREATE_ALL_TYPES).await;
    const MAX_SAFE: i64 = 9_007_199_254_740_991;
    let max_safe: Numeric = "9007199254740991".parse().unwrap();
    let row = AllTypes48 {
        bigint: MAX_SAFE,
        bigserial: MAX_SAFE,
        numeric: max_safe.clone(),
        ..all_types_data()
    };
    db.insert(all_types_48).values(&row).await.unwrap();

    let t = all_types_48;
    assert_unions(
        &db,
        vec![
            (sql!(i16, "{}", t.smallint), 10),
            (sql!(i16, "{}", t.smallserial), 15),
        ],
        vec![],
    )
    .await;
    assert_unions(
        &db,
        vec![
            (sql!(i32, "{}", t.int), 621),
            (sql!(i32, "{}", t.serial), 1),
        ],
        vec![
            (sql!(i32, "{}", t.smallint), 10),
            (sql!(i32, "{}", t.smallserial), 15),
        ],
    )
    .await;
    assert_unions(
        &db,
        vec![
            (sql!(i64, "{}", t.bigint), MAX_SAFE),
            (sql!(i64, "{}", t.bigserial), MAX_SAFE),
        ],
        vec![
            (sql!(i64, "{}", t.int), 621),
            (sql!(i64, "{}", t.serial), 1),
            (sql!(i64, "{}", t.smallint), 10),
            (sql!(i64, "{}", t.smallserial), 15),
        ],
    )
    .await;
    assert_unions(
        &db,
        vec![(sql!(Numeric, "{}", t.numeric), max_safe.clone())],
        vec![
            (sql!(Numeric, "{}", t.bigint), max_safe.clone()),
            (sql!(Numeric, "{}", t.bigserial), max_safe),
            (sql!(Numeric, "{}", t.int), "621".parse().unwrap()),
            (sql!(Numeric, "{}", t.serial), "1".parse().unwrap()),
            (sql!(Numeric, "{}", t.smallint), "10".parse().unwrap()),
            (sql!(Numeric, "{}", t.smallserial), "15".parse().unwrap()),
        ],
    )
    .await;
    assert_unions(
        &db,
        vec![(sql!(f32, "{}", t.real), 1.048_596)],
        vec![
            (sql!(f32, "{}", t.int), 621.0),
            (sql!(f32, "{}", t.serial), 1.0),
            (sql!(f32, "{}", t.smallint), 10.0),
            (sql!(f32, "{}", t.smallserial), 15.0),
        ],
    )
    .await;
    assert_unions(
        &db,
        vec![(sql!(f64, "{}", t.double), 15.353_256_891_242_18)],
        vec![
            (sql!(f64, "{}", t.real), 1.048_596_024_513_244_6),
            (sql!(f64, "{}", t.numeric), 9_007_199_254_740_991.0),
            (sql!(f64, "{}", t.bigint), 9_007_199_254_740_991.0),
            (sql!(f64, "{}", t.bigserial), 9_007_199_254_740_991.0),
            (sql!(f64, "{}", t.int), 621.0),
            (sql!(f64, "{}", t.serial), 1.0),
            (sql!(f64, "{}", t.smallint), 10.0),
            (sql!(f64, "{}", t.smallserial), 15.0),
        ],
    )
    .await;
}

// integration-tests/tests/pg/common-pt2.ts:4000, `assertAllTypesUnions`
// (`all-types.ts:423`), its other types.
#[tokio::test]
async fn all_types_codecs_unions() {
    // A `date` becomes a `timestamptz` at midnight in the session's time zone.
    let db = connect(&format!("{CREATE_ALL_TYPES} set time zone 'UTC';")).await;
    let row = all_types_data();
    db.insert(all_types_48).values(&row).await.unwrap();
    let t = all_types_48;

    // bigint and numeric, past the integers that a double keeps
    assert_unions(
        &db,
        vec![
            (sql!(i64, "{}", t.bigint), row.bigint),
            (sql!(i64, "{}", t.bigserial), row.bigserial),
        ],
        vec![],
    )
    .await;
    assert_unions(
        &db,
        vec![(sql!(Numeric, "{}", t.numeric), row.numeric.clone())],
        vec![
            (sql!(Numeric, "{}", t.bigint), row.numeric.clone()),
            (sql!(Numeric, "{}", t.bigserial), row.numeric.clone()),
        ],
    )
    .await;

    // text
    assert_self_union(&db, sql!(String, "{}", t.varchar), row.varchar.clone()).await;
    assert_unions(
        &db,
        vec![(sql!(String, "{}", t.text), row.text.clone())],
        vec![(sql!(String, "{}", t.varchar), row.varchar.clone())],
    )
    .await;

    // date
    let midnight = datetime(2025, 3, 12, 0, 0, 0, 0);
    assert_self_union(&db, sql!(Date, "{}", t.date), row.date).await;
    assert_unions(
        &db,
        vec![(sql!(DateTime, "{}", t.timestamp), row.timestamp)],
        vec![(sql!(DateTime, "{}", t.date), midnight)],
    )
    .await;
    assert_unions(
        &db,
        vec![(sql!(Timestamp, "{}", t.timestamp_tz), row.timestamp_tz)],
        vec![
            (sql!(Timestamp, "{}", t.date), utc(midnight)),
            (sql!(Timestamp, "{}", t.timestamp), utc(row.timestamp)),
        ],
    )
    .await;

    // json and jsonb
    assert_unions(
        &db,
        vec![
            (sql!(serde_json::Value, "{}", t.json), row.json.clone()),
            (sql!(serde_json::Value, "{}", t.json1), row.json1.clone()),
            (sql!(serde_json::Value, "{}", t.json2), row.json2.clone()),
            (sql!(serde_json::Value, "{}", t.json3), row.json3.clone()),
        ],
        vec![],
    )
    .await;
    assert_unions(
        &db,
        vec![
            (sql!(serde_json::Value, "{}", t.jsonb), row.jsonb.clone()),
            (sql!(serde_json::Value, "{}", t.jsonb1), row.jsonb1.clone()),
            (sql!(serde_json::Value, "{}", t.jsonb2), row.jsonb2.clone()),
            (sql!(serde_json::Value, "{}", t.jsonb3), row.jsonb3.clone()),
        ],
        vec![],
    )
    .await;

    // types that combine only with themselves
    assert_self_union(&db, sql!(String, "{}", t.char), row.char).await;
    assert_self_union(&db, sql!(Uuid, "{}", t.uuid), row.uuid).await;
    assert_self_union(&db, sql!(Interval, "{}", t.interval), row.interval).await;
    assert_self_union(&db, sql!(Time, "{}", t.time), row.time).await;
    assert_self_union(&db, sql!(bool, "{}", t.bool), row.bool).await;
    assert_self_union(&db, sql!(Vec<u8>, "{}", t.bytea), row.bytea).await;
    assert_self_union(&db, sql!(En48, "{}", t.en), row.en).await;
    assert_self_union(&db, sql!(Line, "{}", t.line), row.line).await;
    assert_self_union(&db, sql!(Point, "{}", t.point), row.point).await;
}

/// Drizzle's `boundsTable` (`all-types.ts:1155`). Its modes `bigint` and `string`
/// hold the same values, which are the `big` columns here. The `num` columns hold
/// the values of its mode `number`.
#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "all_types_bounds", ident = all_types_bounds)]
struct Bounds {
    #[column(primary_key)]
    id: i32,
    bigint_big: Option<i64>,
    bigint_num: Option<i64>,
    bigserial_big: i64,
    bigserial_num: i64,
    numeric_big: Option<Numeric>,
    numeric_num: Option<Numeric>,
}

const CREATE_BOUNDS: &str = "create temporary table all_types_bounds (
    id integer primary key,
    bigint_big bigint,
    bigint_num bigint,
    bigserial_big bigint not null,
    bigserial_num bigint not null,
    numeric_big numeric,
    numeric_num numeric
);";

/// Drizzle's `boundsData` (`all-types.ts:1201`).
fn bounds_data() -> [Bounds; 8] {
    #[expect(clippy::unwrap_used, reason = "fixed literals that parse")]
    let row = |id, big: i64, numeric_big: &str, num: i64| Bounds {
        id,
        bigint_big: Some(big),
        bigint_num: Some(num),
        bigserial_big: big,
        bigserial_num: num,
        numeric_big: Some(numeric_big.parse().unwrap()),
        numeric_num: Some(num.to_string().parse().unwrap()),
    };
    [
        row(1, 1, "1", 1),
        row(
            2,
            9_007_199_254_740_991,
            "9007199254740991",
            9_007_199_254_740_991,
        ),
        row(
            3,
            9_007_199_254_740_993,
            "9007199254740993",
            -9_007_199_254_740_991,
        ),
        row(4, 5_044_565_289_845_416_380, "5044565289845416380", 0),
        row(5, -9_007_199_254_740_993, "-9007199254740993", -1),
        // The range of `bigint`, and a `numeric` that no 64-bit integer holds.
        row(
            6,
            i64::MAX,
            "170141183460469231731687303715884105727",
            123_456_789,
        ),
        row(
            7,
            i64::MIN,
            "-170141183460469231731687303715884105728",
            -123_456_789,
        ),
        Bounds {
            id: 8,
            bigint_big: None,
            bigint_num: None,
            bigserial_big: 0,
            bigserial_num: 0,
            numeric_big: None,
            numeric_num: None,
        },
    ]
}

// integration-tests/tests/pg/common-pt2.ts:4000, `assertAllTypesBounds`
// (`all-types.ts:1344`)
#[tokio::test]
async fn all_types_codecs_bounds() {
    let db = connect(CREATE_BOUNDS).await;
    let data = bounds_data();

    db.insert(all_types_bounds).values(&data).await.unwrap();

    let rows = db
        .select(())
        .from(all_types_bounds)
        .order_by(all_types_bounds.id)
        .all()
        .await
        .unwrap();
    assert_eq!(rows, data);
    let nested = read_as_one_list(&db, all_types_bounds, &[]).await;
    assert_eq!(nested.unwrap(), data);
}

/// Drizzle's `temporalBoundsTable` (`all-types.ts:1370`), read with jiff's types.
/// Drizzle has a `date` and a `string` mode, one column each. Here both are one
/// column with the values of the `string` mode, because those of the `date` mode
/// are the same moments cut to milliseconds, all that a JS `Date` holds. The
/// column `time` is left out, because one row has `24:00:00`.
#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "all_types_temporal_bounds", ident = temporal_bounds)]
struct TemporalBounds {
    #[column(primary_key)]
    id: i32,
    date: Option<Date>,
    timestamp: Option<DateTime>,
    timestamp_tz: Option<Timestamp>,
    arr_timestamp_tz: Option<Vec<Timestamp>>,
}

/// The number that Postgres stores for a `date`, a `timestamp`, a `timestamptz`
/// or a `time`. It holds every value of these types, where jiff's stop at the
/// year 9999.
#[derive(Debug, Clone, PartialEq)]
struct StoredTime(Value);

impl IntoValue for StoredTime {
    fn into_value(self) -> Value {
        self.0
    }
}

impl FromValue for StoredTime {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        match value {
            ValueRef::Date(days) => Ok(Self(Value::Date(days))),
            ValueRef::Timestamp(micros) => Ok(Self(Value::Timestamp(micros))),
            ValueRef::TimestampTz(micros) => Ok(Self(Value::TimestampTz(micros))),
            ValueRef::Time(micros) => Ok(Self(Value::Time(micros))),
            other => Err(FromValueError::wrong_type("a date or time type", other)),
        }
    }
}

/// The table of [`TemporalBounds`], with every column read as [`StoredTime`].
#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "all_types_temporal_bounds", ident = stored_temporal_bounds)]
struct StoredTemporalBounds {
    #[column(primary_key)]
    id: i32,
    date: Option<StoredTime>,
    timestamp: Option<StoredTime>,
    timestamp_tz: Option<StoredTime>,
    time: Option<StoredTime>,
    arr_timestamp_tz: Option<Vec<StoredTime>>,
}

/// The same rows as the text that Postgres prints in UTC.
#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "temporal_bounds_text", ident = temporal_bounds_text)]
struct TemporalBoundsText {
    id: i32,
    date: Option<String>,
    timestamp: Option<String>,
    timestamp_tz: Option<String>,
    time: Option<String>,
    arr_timestamp_tz: Option<String>,
}

const CREATE_TEMPORAL_BOUNDS: &str = "
    set time zone 'UTC';
    create temporary table temporal_bounds_text (
        id integer primary key,
        date text,
        timestamp text,
        timestamp_tz text,
        time text,
        arr_timestamp_tz text
    );
    create temporary table all_types_temporal_bounds (
        id integer primary key,
        date date,
        timestamp timestamp(6),
        timestamp_tz timestamp(6) with time zone,
        time time(6),
        arr_timestamp_tz timestamp(6) with time zone[]
    );";

/// Drizzle's `temporalBoundsData` (`all-types.ts:1424`), its columns with the mode
/// `string`. The comment above it says why each value is there.
fn temporal_bounds_text_data() -> Vec<TemporalBoundsText> {
    let row = |id, date: &str, timestamp: &str, timestamp_tz: &str| TemporalBoundsText {
        id,
        date: Some(date.to_owned()),
        timestamp: Some(timestamp.to_owned()),
        timestamp_tz: Some(timestamp_tz.to_owned()),
        time: None,
        arr_timestamp_tz: Some(format!(r#"{{"{timestamp_tz}"}}"#)),
    };
    let text = |text: &str| Some(text.to_owned());
    vec![
        TemporalBoundsText {
            time: text("00:00:00"),
            ..row(
                1,
                "1970-01-01",
                "1970-01-01 00:00:00",
                "1970-01-01 00:00:00+00",
            )
        },
        TemporalBoundsText {
            time: text("23:59:59.999999"),
            ..row(
                2,
                "1969-12-31",
                "1969-12-31 23:59:59.999999",
                "1969-12-31 23:59:59.999999+00",
            )
        },
        TemporalBoundsText {
            time: text("24:00:00"),
            arr_timestamp_tz: text(r#"{"2024-02-29 12:34:56.789+00","1970-01-01 00:00:00+00"}"#),
            ..row(
                3,
                "2024-02-29",
                "2024-02-29 12:34:56.789",
                "2024-02-29 12:34:56.789+00",
            )
        },
        row(
            4,
            "0001-01-01",
            "0001-01-01 00:00:00",
            "0001-01-01 00:00:00+00",
        ),
        row(
            5,
            "0099-12-31",
            "0099-12-31 23:59:59.999999",
            "0099-12-31 23:59:59.999999+00",
        ),
        row(
            6,
            "9999-12-31",
            "9999-12-31 23:59:59.999999",
            "9999-12-31 23:59:59.999999+00",
        ),
        TemporalBoundsText {
            arr_timestamp_tz: text(r#"{"10000-01-01 00:00:00+00","59009-01-01 00:00:00+00"}"#),
            ..row(
                7,
                "10000-01-01",
                "10000-01-01 00:00:00",
                "10000-01-01 00:00:00+00",
            )
        },
        row(
            8,
            "275760-09-13",
            "275760-09-13 00:00:00",
            "275760-09-13 00:00:00+00",
        ),
        row(
            9,
            "0001-01-01 BC",
            "0001-01-01 00:00:00 BC",
            "0001-01-01 00:00:00+00 BC",
        ),
        TemporalBoundsText {
            arr_timestamp_tz: text("{}"),
            ..row(10, "infinity", "-infinity", "infinity")
        },
        TemporalBoundsText {
            id: 11,
            date: None,
            timestamp: None,
            timestamp_tz: None,
            time: None,
            arr_timestamp_tz: None,
        },
        row(
            12,
            "0002-12-31 BC",
            "0002-12-31 23:59:59.999 BC",
            "0002-12-31 23:59:59.999+00 BC",
        ),
        row(
            13,
            "4714-11-24 BC",
            "4714-11-24 00:00:00 BC",
            "4714-11-24 00:00:00+00 BC",
        ),
        row(
            14,
            "0001-02-29 BC",
            "0001-02-29 12:00:00 BC",
            "0001-02-29 12:00:00+00 BC",
        ),
        row(
            15,
            "1880-01-01",
            "1880-01-01 00:00:00",
            "1880-01-01 00:00:00+00",
        ),
        row(
            16,
            "2300-06-15",
            "2300-06-15 12:34:56.789999",
            "2300-06-15 12:34:56.789999+00",
        ),
        row(
            17,
            "2999-12-31",
            "2999-12-31 23:59:59.999999",
            "2999-12-31 23:59:59.999999+00",
        ),
        row(
            18,
            "1500-01-01",
            "1500-01-01 00:00:00.999999",
            "1500-01-01 00:00:00.999999+00",
        ),
        row(
            19,
            "6000-03-15",
            "6000-03-15 10:20:30.125",
            "6000-03-15 10:20:30.125+00",
        ),
        row(
            20,
            "1000-07-01 BC",
            "1000-07-01 08:00:00.001 BC",
            "1000-07-01 08:00:00.001+00 BC",
        ),
        row(
            21,
            "50000-01-01",
            "50000-01-01 00:00:02",
            "50000-01-01 00:00:02+00",
        ),
        row(
            22,
            "200000-06-01",
            "200000-06-01 12:00:08",
            "200000-06-01 12:00:08+00",
        ),
    ]
}

/// The rows of [`temporal_bounds_text_data`] with a value that jiff cannot hold.
const OUTSIDE_JIFF: [i32; 6] = [6, 7, 8, 10, 21, 22];

/// `civil` as a moment in UTC.
#[expect(clippy::unwrap_used, reason = "fixed literals in jiff's range")]
fn utc(civil: DateTime) -> Timestamp {
    TimeZone::UTC.to_timestamp(civil).unwrap()
}

/// The other rows of [`temporal_bounds_text_data`]. jiff counts the year 1 BC as
/// year 0 and 2 BC as year -1.
fn temporal_bounds_data() -> Vec<TemporalBounds> {
    let row = |id, moment: DateTime| TemporalBounds {
        id,
        date: Some(moment.date()),
        timestamp: Some(moment),
        timestamp_tz: Some(utc(moment)),
        arr_timestamp_tz: Some(vec![utc(moment)]),
    };
    let leap_day = datetime(2024, 2, 29, 12, 34, 56, 789_000_000);
    vec![
        row(1, datetime(1970, 1, 1, 0, 0, 0, 0)),
        row(2, datetime(1969, 12, 31, 23, 59, 59, 999_999_000)),
        TemporalBounds {
            arr_timestamp_tz: Some(vec![utc(leap_day), Timestamp::UNIX_EPOCH]),
            ..row(3, leap_day)
        },
        row(4, datetime(1, 1, 1, 0, 0, 0, 0)),
        row(5, datetime(99, 12, 31, 23, 59, 59, 999_999_000)),
        row(9, datetime(0, 1, 1, 0, 0, 0, 0)),
        TemporalBounds {
            id: 11,
            date: None,
            timestamp: None,
            timestamp_tz: None,
            arr_timestamp_tz: None,
        },
        row(12, datetime(-1, 12, 31, 23, 59, 59, 999_000_000)),
        row(13, datetime(-4713, 11, 24, 0, 0, 0, 0)),
        row(14, datetime(0, 2, 29, 12, 0, 0, 0)),
        row(15, datetime(1880, 1, 1, 0, 0, 0, 0)),
        row(16, datetime(2300, 6, 15, 12, 34, 56, 789_999_000)),
        row(17, datetime(2999, 12, 31, 23, 59, 59, 999_999_000)),
        row(18, datetime(1500, 1, 1, 0, 0, 0, 999_999_000)),
        row(19, datetime(6000, 3, 15, 10, 20, 30, 125_000_000)),
        row(20, datetime(-999, 7, 1, 8, 0, 0, 1_000_000)),
    ]
}

/// A database whose temporal bounds table was filled from the text, by Postgres.
#[expect(clippy::unwrap_used, reason = "test setup fails the test loudly")]
async fn connect_with_temporal_bounds() -> Database {
    let db = connect(CREATE_TEMPORAL_BOUNDS).await;
    db.insert(temporal_bounds_text)
        .values(&temporal_bounds_text_data())
        .await
        .unwrap();
    db.execute(sql!(
        "insert into {} select id, date::date, timestamp::timestamp, timestamp_tz::timestamptz,
            time::time, arr_timestamp_tz::timestamptz[] from {}",
        temporal_bounds,
        temporal_bounds_text
    ))
    .await
    .unwrap();
    db
}

/// The temporal bounds table as the text that Postgres prints.
async fn printed_temporal_bounds(db: &Database) -> Result<Vec<TemporalBoundsText>, Error> {
    db.execute(sql!(
        "select id, date::text, timestamp::text, timestamp_tz::text, time::text,
            arr_timestamp_tz::text from {} order by id",
        temporal_bounds
    ))
    .rows()
    .await
}

// integration-tests/tests/pg/common-pt2.ts:4000, `assertAllTypesTemporalBounds`
// (`all-types.ts:1684`). Drizzle then adds 999 microseconds, to see that a JS
// `Date` drops them. Here every microsecond is read and written.
#[tokio::test]
async fn all_types_codecs_temporal_bounds() {
    let db = connect_with_temporal_bounds().await;
    let data = temporal_bounds_data();

    let rows = db
        .select(())
        .from(temporal_bounds)
        .where_(not_in_array(temporal_bounds.id, OUTSIDE_JIFF))
        .order_by(temporal_bounds.id)
        .all()
        .await
        .unwrap();
    assert_eq!(rows, data);

    db.delete(temporal_bounds).await.unwrap();
    db.insert(temporal_bounds).values(&data).await.unwrap();
    let nested = read_as_one_list(&db, temporal_bounds, &[]).await;
    assert_eq!(nested.unwrap(), data);
    let expected: Vec<TemporalBoundsText> = temporal_bounds_text_data()
        .into_iter()
        .filter(|row| !OUTSIDE_JIFF.contains(&row.id))
        .map(|row| TemporalBoundsText { time: None, ..row })
        .collect();
    assert_eq!(printed_temporal_bounds(&db).await.unwrap(), expected);
}

/// Checks that Postgres returned a value that the Rust type cannot hold.
fn assert_invalid<T: Debug>(result: Result<T, Error>) {
    let is_invalid = matches!(
        &result,
        Err(Error::Decode(error)) if matches!(error.reason(), FromValueError::Invalid(_))
    );
    assert!(is_invalid, "expected a decode error, got {result:?}");
}

#[tokio::test]
async fn a_time_outside_jiff_is_an_error_and_never_another_time() {
    let db = connect_with_temporal_bounds().await;

    for id in OUTSIDE_JIFF {
        let row = db
            .select(())
            .from(temporal_bounds)
            .where_(eq(temporal_bounds.id, id))
            .one()
            .await;
        assert_invalid(row);
    }

    // The last day of 9999 fits a `Date` and a `DateTime`, but a `Timestamp` ends
    // a day earlier.
    let last_day = db
        .select((temporal_bounds.date, temporal_bounds.timestamp))
        .from(temporal_bounds)
        .where_(eq(temporal_bounds.id, 6))
        .one()
        .await
        .unwrap();
    let last_moment = datetime(9999, 12, 31, 23, 59, 59, 999_999_000);
    assert_eq!(last_day, (Some(date(9999, 12, 31)), Some(last_moment)));

    let time_of = |id: i32| {
        db.select((sql!(Time, "{}", stored_temporal_bounds.time),))
            .from(stored_temporal_bounds)
            .where_(eq(stored_temporal_bounds.id, id))
            .one()
    };
    assert_eq!(time_of(1).await.unwrap(), (time(0, 0, 0, 0),));
    assert_eq!(time_of(2).await.unwrap(), (time(23, 59, 59, 999_999_000),));
    assert_invalid(time_of(3).await);
}

/// Every row of the table, as Postgres stores it.
async fn stored_rows(db: &impl Session<Error = Error>) -> Result<Vec<StoredTemporalBounds>, Error> {
    db.select(())
        .from(stored_temporal_bounds)
        .order_by(stored_temporal_bounds.id)
        .all()
        .await
}

// The rows of `assertAllTypesTemporalBounds` that jiff cannot hold are read and
// written by a custom type.
#[tokio::test]
async fn a_custom_type_holds_every_time_of_postgres() {
    let db = connect_with_temporal_bounds().await;
    let stored = stored_rows(&db).await.unwrap();
    assert_eq!(stored.len(), 22);
    let nested = read_as_one_list(&db, stored_temporal_bounds, &[]).await;
    assert_eq!(nested.unwrap(), stored);

    db.delete(stored_temporal_bounds).await.unwrap();
    db.insert(stored_temporal_bounds)
        .values(&stored)
        .await
        .unwrap();

    assert_eq!(
        printed_temporal_bounds(&db).await.unwrap(),
        temporal_bounds_text_data()
    );
}

// integration-tests/tests/pg/common-pt2.ts:4084, `assertAllTypesTemporalBoundsInSessions`
// (`all-types.ts:1721`)
#[tokio::test]
async fn all_types_codecs_non_utc_session() {
    let db = connect_with_temporal_bounds().await;
    let data = temporal_bounds_data();
    let stored = stored_rows(&db).await.unwrap();

    for time_zone in ["Europe/Kyiv", "Asia/Kathmandu", "America/St_Johns"] {
        db.transaction(async |tx| {
            tx.execute(sql!("set local time zone {}", time_zone).inline_params())
                .await?;

            tx.delete(temporal_bounds).await?;
            tx.insert(temporal_bounds).values(&data).await?;
            let rows = tx
                .select(())
                .from(temporal_bounds)
                .order_by(temporal_bounds.id)
                .all()
                .await?;
            assert_eq!(rows, data, "{time_zone}");
            let nested = read_as_one_list(tx, temporal_bounds, &[]).await?;
            assert_eq!(nested, data, "{time_zone}");

            tx.delete(stored_temporal_bounds).await?;
            tx.insert(stored_temporal_bounds).values(&stored).await?;
            assert_eq!(stored_rows(tx).await?, stored, "{time_zone}");
            Ok::<_, Error>(())
        })
        .await
        .unwrap();
    }
}

/// Drizzle's `nullElementsTable` (`all-types.ts:1791`) without the network types
/// and the extra columns for each `mode`, as in [`AllTypes48`].
#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "all_types_null_elements", ident = all_types_null_elements)]
struct NullElements {
    #[column(primary_key)]
    id: i32,
    arrint: Vec<Option<i32>>,
    mtxint: Vec<Vec<Option<i32>>>,
    arrbigint: Vec<Option<i64>>,
    mtxbigint: Vec<Vec<Option<i64>>>,
    arrbool: Vec<Option<bool>>,
    arrbytea: Vec<Option<Vec<u8>>>,
    mtxbytea: Vec<Vec<Option<Vec<u8>>>>,
    arrchar: Vec<Option<String>>,
    arrdate: Vec<Option<Date>>,
    arrdouble: Vec<Option<f64>>,
    arrenum: Vec<Option<En48>>,
    arrinterval: Vec<Option<Interval>>,
    arrjson: Vec<Option<serde_json::Value>>,
    arrjsonb: Vec<Option<serde_json::Value>>,
    arrline: Vec<Option<Line>>,
    arrnumeric: Vec<Option<Numeric>>,
    arrpoint: Vec<Option<Point>>,
    arrreal: Vec<Option<f32>>,
    arrsmallint: Vec<Option<i16>>,
    arrtext: Vec<Option<String>>,
    arrtime: Vec<Option<Time>>,
    arrtimestamp: Vec<Option<DateTime>>,
    mtxtimestamp: Vec<Vec<Option<DateTime>>>,
    #[column(name = "arrtimestampTz")]
    arrtimestamp_tz: Vec<Option<Timestamp>>,
    arruuid: Vec<Option<Uuid>>,
    arrvarchar: Vec<Option<String>>,
}

const CREATE_NULL_ELEMENTS: &str = r#"
    create type pg_temp.en_null_elements as enum ('enVal1', 'enVal2');
    create temporary table all_types_null_elements (
        id integer primary key,
        arrint integer[] not null,
        mtxint integer[][] not null,
        arrbigint bigint[] not null,
        mtxbigint bigint[][] not null,
        arrbool boolean[] not null,
        arrbytea bytea[] not null,
        mtxbytea bytea[][] not null,
        arrchar char[] not null,
        arrdate date[] not null,
        arrdouble double precision[] not null,
        arrenum pg_temp.en_null_elements[] not null,
        arrinterval interval[] not null,
        arrjson json[] not null,
        arrjsonb jsonb[] not null,
        arrline line[] not null,
        arrnumeric numeric[] not null,
        arrpoint point[] not null,
        arrreal real[] not null,
        arrsmallint smallint[] not null,
        arrtext text[] not null,
        arrtime time[] not null,
        arrtimestamp timestamp[] not null,
        mtxtimestamp timestamp[][] not null,
        "arrtimestampTz" timestamptz[] not null,
        arruuid uuid[] not null,
        arrvarchar varchar[] not null
    );"#;

/// `[first, None, second]`, the shape of every array in Drizzle's first row.
fn null_between<T>([first, second]: [T; 2]) -> Vec<Option<T>> {
    vec![Some(first), None, Some(second)]
}

/// `[[first, None], [None, second]]`, the shape of its two-dimensional arrays.
fn null_in_each_row<T>(first: T, second: T) -> Vec<Vec<Option<T>>> {
    vec![vec![Some(first), None], vec![None, Some(second)]]
}

/// Drizzle's `nullElementsData` (`all-types.ts:1932`).
#[expect(clippy::unwrap_used, reason = "fixed literals that parse")]
fn null_elements_data() -> [NullElements; 2] {
    let months = |months| Interval {
        months,
        ..Interval::default()
    };
    let line = |a, b, c| Line { a, b, c };
    let first_timestamp = datetime(2025, 3, 12, 1, 32, 41, 623_000_000);
    let second_timestamp = datetime(1990, 1, 1, 0, 0, 0, 0);
    [
        NullElements {
            id: 1,
            arrint: null_between([621, -5]),
            mtxint: null_in_each_row(1, 2),
            arrbigint: null_between([5_044_565_289_845_416_380, i64::MIN]),
            mtxbigint: null_in_each_row(5_044_565_289_845_416_380, i64::MIN),
            arrbool: null_between([true, false]),
            arrbytea: null_between([b"BYTES".to_vec(), b"BYTES2".to_vec()]),
            mtxbytea: null_in_each_row(b"BYTES".to_vec(), b"BYTES2".to_vec()),
            arrchar: null_between(["c", "d"].map(str::to_owned)),
            arrdate: null_between([date(2025, 3, 12), date(1990, 1, 1)]),
            arrdouble: null_between([15.353_256_891_242_18, -0.5]),
            arrenum: null_between([En48::EnVal1, En48::EnVal2]),
            // `-2 mons` and `1 year 2 mons`.
            arrinterval: null_between([months(-2), months(14)]),
            arrjson: null_between([
                json!({ "str": "strval", "arr": ["str", 10] }),
                json!({ "other": [1, 2, 3] }),
            ]),
            arrjsonb: null_between([
                json!({ "arr": ["strb", 11], "str": "strvalb" }),
                json!({ "other": [4, 5, 6] }),
            ]),
            arrline: null_between([line(1.0, 2.0, 3.0), line(-4.0, 5.5, 6.0)]),
            arrnumeric: null_between(
                ["5044565289845416380", "-0.0001"].map(|text| text.parse().unwrap()),
            ),
            arrpoint: null_between([Point { x: 24.5, y: 49.6 }, Point { x: -1.5, y: 0.0 }]),
            arrreal: null_between([1.048_596, -2.5]),
            arrsmallint: null_between([10, -20]),
            // The text `NULL` is not the value `NULL`.
            arrtext: null_between(["TEXT STRING", "NULL"].map(str::to_owned)),
            arrtime: null_between([time(13, 59, 28, 0), time(0, 0, 0, 0)]),
            arrtimestamp: null_between([first_timestamp, second_timestamp]),
            mtxtimestamp: null_in_each_row(first_timestamp, second_timestamp),
            arrtimestamp_tz: null_between([utc(first_timestamp), utc(second_timestamp)]),
            arruuid: null_between([
                "b77c9eef-8e28-4654-88a1-7221b46d2a1c".parse().unwrap(),
                Uuid::nil(),
            ]),
            arrvarchar: null_between(["C4-", "second"].map(str::to_owned)),
        },
        NullElements {
            id: 2,
            arrint: vec![None],
            mtxint: vec![vec![None]],
            arrbigint: vec![None],
            mtxbigint: vec![vec![None]],
            arrbool: vec![None],
            arrbytea: vec![None],
            mtxbytea: vec![vec![None]],
            arrchar: vec![None],
            arrdate: vec![None],
            arrdouble: vec![None],
            arrenum: vec![None],
            arrinterval: vec![None],
            arrjson: vec![None],
            arrjsonb: vec![None],
            arrline: vec![None],
            arrnumeric: vec![None],
            arrpoint: vec![None],
            arrreal: vec![None],
            arrsmallint: vec![None],
            arrtext: vec![None],
            arrtime: vec![None],
            arrtimestamp: vec![None],
            mtxtimestamp: vec![vec![None]],
            arrtimestamp_tz: vec![None],
            arruuid: vec![None],
            arrvarchar: vec![None],
        },
    ]
}

// integration-tests/tests/pg/common-pt2.ts:4073, `assertAllTypesNullArrayElements`
// (`all-types.ts:2019`)
#[tokio::test]
async fn all_types_codecs_null_array_elements() {
    let db = connect(CREATE_NULL_ELEMENTS).await;
    let table = all_types_null_elements;
    let data = null_elements_data();

    db.insert(table).values(&data).await.unwrap();

    // Each `None` is a SQL `NULL`, also in the JSON arrays.
    let with_null_elements = db
        .select((table.id,))
        .from(table)
        .where_(sql!(
            "array_position({}, null) is not null \
             and array_position({}::text[], null) is not null \
             and array_position({}, null) is not null",
            table.arrtext,
            table.arrjson,
            table.arrjsonb
        ))
        .order_by(table.id)
        .all()
        .await
        .unwrap();
    assert_eq!(with_null_elements, [(1,), (2,)]);

    let rows = db
        .select(())
        .from(table)
        .order_by(table.id)
        .all()
        .await
        .unwrap();
    assert_eq!(rows, data);
    let nested = read_as_one_list(&db, table, &ENUM_CASTS).await;
    assert_eq!(nested.unwrap(), data);
}
