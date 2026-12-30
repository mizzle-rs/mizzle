//! Array columns on Postgres, read and written as `Vec<T>`, one `Vec` per
//! dimension. Setup and isolation are described in `common/mod.rs`.

mod common;

use common::{assert_postgres_error, connect, decode_error};
use mizzle::prelude::*;
use mizzle::{FromValueError, Interval, Numeric};
use serde_json::json;

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "employees")]
struct Employee {
    id: i32,
    pay_by_quarter: Vec<i32>,
    schedule: Vec<Vec<String>>,
    scores: Option<Vec<Option<i32>>>,
}

const CREATE_EMPLOYEES: &str = "create temporary table employees (
    id integer primary key,
    pay_by_quarter integer[] not null,
    schedule text[][] not null,
    scores integer[]
);";

fn strings<const N: usize>(values: [&str; N]) -> Vec<String> {
    values.map(str::to_owned).to_vec()
}

fn john() -> Employee {
    Employee {
        id: 1,
        pay_by_quarter: vec![10_000, 10_000, 10_000, 10_000],
        schedule: vec![
            strings(["meeting", "lunch"]),
            strings(["training", "presentation"]),
        ],
        scores: Some(vec![Some(1), None]),
    }
}

fn carol() -> Employee {
    Employee {
        id: 2,
        pay_by_quarter: vec![20_000, 25_000],
        schedule: vec![strings(["breakfast", "consulting"])],
        scores: None,
    }
}

#[tokio::test]
async fn array_values_round_trip() {
    let db = connect(CREATE_EMPLOYEES).await;
    let empty = Employee {
        id: 3,
        pay_by_quarter: Vec::new(),
        schedule: Vec::new(),
        scores: Some(Vec::new()),
    };
    let rows = [john(), carol(), empty];

    db.insert(employees).values(&rows).await.unwrap();
    let result = db
        .select(())
        .from(employees)
        .order_by(employees.id)
        .all()
        .await
        .unwrap();

    assert_eq!(result, rows);
}

#[tokio::test]
async fn postgres_prints_the_same_arrays() {
    let db = connect(CREATE_EMPLOYEES).await;
    db.insert(employees).values(&john()).await.unwrap();

    let text: Vec<(String, String, String)> = db
        .query_raw(
            "select pay_by_quarter::text, schedule::text, scores::text from employees",
            &[],
        )
        .await
        .unwrap();

    assert_eq!(
        text,
        [(
            "{10000,10000,10000,10000}".to_owned(),
            "{{meeting,lunch},{training,presentation}}".to_owned(),
            "{1,NULL}".to_owned(),
        )]
    );
}

type BuiltArrays = (
    Vec<i32>,
    Vec<Vec<i64>>,
    Vec<String>,
    Vec<i32>,
    Vec<Option<String>>,
);

#[tokio::test]
async fn arrays_built_by_postgres_read_back() {
    let db = connect("").await;

    let rows: Vec<BuiltArrays> = db
        .query_raw(
            "select array[1, 2], '{{1,2},{3,4}}'::int8[], array[]::text[],
                    '[0:1]={5,6}'::int4[], array[null, 'a']",
            &[],
        )
        .await
        .unwrap();

    assert_eq!(
        rows,
        [(
            vec![1, 2],
            vec![vec![1, 2], vec![3, 4]],
            Vec::new(),
            vec![5, 6],
            vec![None, Some("a".to_owned())],
        )]
    );
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "every_type")]
struct EveryType {
    flags: Vec<bool>,
    small: Vec<i16>,
    big: Vec<i64>,
    reals: Vec<f32>,
    doubles: Vec<f64>,
    names: Vec<String>,
    ids: Vec<uuid::Uuid>,
    documents: Vec<serde_json::Value>,
    notes: Vec<serde_json::Value>,
    prices: Vec<Numeric>,
    instants: Vec<jiff::Timestamp>,
    days: Vec<jiff::civil::Date>,
    lengths: Vec<Interval>,
    files: Vec<Vec<u8>>,
}

#[tokio::test]
async fn arrays_of_every_element_type_round_trip() {
    let db = connect(
        "create temporary table every_type (
            flags boolean[] not null,
            small smallint[] not null,
            big bigint[] not null,
            reals real[] not null,
            doubles double precision[] not null,
            names varchar(10)[] not null,
            ids uuid[] not null,
            documents jsonb[] not null,
            notes json[] not null,
            prices numeric[] not null,
            instants timestamptz[] not null,
            days date[] not null,
            lengths interval[] not null,
            files bytea[] not null
        );",
    )
    .await;
    let row = EveryType {
        flags: vec![true, false],
        small: vec![i16::MIN, 7],
        big: vec![i64::MAX],
        reals: vec![0.5],
        doubles: vec![-1.25, 1e300],
        names: strings(["a", "", "ü"]),
        ids: vec![uuid::Uuid::from_u128(
            0x0123_4567_89ab_cdef_0123_4567_89ab_cdef,
        )],
        documents: vec![json!({"a": [1, 2]}), json!(null)],
        notes: vec![json!("text")],
        prices: vec!["10.99".parse().unwrap(), "-0.001".parse().unwrap()],
        instants: vec!["2024-02-29T12:34:56.789012Z".parse().unwrap()],
        days: vec![jiff::civil::date(1999, 12, 31)],
        lengths: vec![Interval {
            months: 14,
            days: 3,
            microseconds: 1,
        }],
        files: vec![vec![0, 255], Vec::new()],
    };

    db.insert(every_type).values(&row).await.unwrap();
    let result = db.select(()).from(every_type).all().await.unwrap();

    assert_eq!(result, [row]);
}

#[tokio::test]
async fn an_array_column_compares_with_an_array() {
    let db = connect(CREATE_EMPLOYEES).await;
    db.insert(employees)
        .values(&[john(), carol()])
        .await
        .unwrap();

    let rows = db
        .select(())
        .from(employees)
        .where_(eq(employees.pay_by_quarter, vec![20_000, 25_000]))
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [carol()]);
}

#[tokio::test]
async fn an_array_parameter_feeds_any() {
    let db = connect(CREATE_EMPLOYEES).await;
    db.insert(employees)
        .values(&[john(), carol()])
        .await
        .unwrap();

    let rows = db
        .select(())
        .from(employees)
        .where_(sql!("{} = any({})", employees.id, vec![2, 3]))
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [carol()]);
}

#[tokio::test]
async fn sub_arrays_of_different_lengths_are_a_postgres_error() {
    let db = connect(CREATE_EMPLOYEES).await;
    let ragged = Employee {
        schedule: vec![strings(["meeting", "lunch"]), strings(["training"])],
        ..carol()
    };

    let error = db.insert(employees).values(&ragged).await.unwrap_err();

    assert_postgres_error(
        error,
        "cannot bind an array whose sub-arrays have different lengths",
    );
}

#[tokio::test]
async fn an_array_parameter_for_a_text_column_is_a_postgres_error() {
    let db = connect("create temporary table notes (body text);").await;

    let error = db
        .query_raw::<(String,)>(
            "select body from notes where body = $1",
            &[(&vec![1].into_value()).into()],
        )
        .await
        .unwrap_err();

    assert_postgres_error(
        error,
        "cannot bind an array to a parameter of Postgres type `text`",
    );
}

#[tokio::test]
async fn an_element_of_another_type_is_a_postgres_error() {
    let db = connect("").await;

    let error = db
        .query_raw::<(Vec<i32>,)>("select $1::int4[]", &[(&vec!["1"].into_value()).into()])
        .await
        .unwrap_err();

    assert_postgres_error(
        error,
        "cannot convert between the Rust type `&str` and the Postgres type `int4`",
    );
}

#[tokio::test]
async fn an_array_of_an_unsupported_type_is_a_decode_error() {
    let db = connect("").await;

    let error = db
        .query_raw::<(Vec<String>,)>("select array['127.0.0.1'::inet]", &[])
        .await
        .unwrap_err();

    let error = decode_error(error);
    assert_eq!(
        error.reason(),
        &FromValueError::UnsupportedType("_inet".to_owned())
    );
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "table_high_dim")]
struct HighDim {
    id: i32,
    cube: Option<Vec<Vec<Vec<i32>>>>,
    dim5: Vec<Vec<Vec<Vec<Vec<i32>>>>>,
}

// The columns of `type-tests/pg/array-dimensions.ts:21` and `:76`.
#[tokio::test]
async fn arrays_of_three_and_five_dimensions_round_trip() {
    let db = connect(
        "create temporary table table_high_dim (
            id integer primary key,
            cube integer[][][],
            dim5 integer[][][][][] not null
        )",
    )
    .await;
    let row = HighDim {
        id: 1,
        cube: Some(vec![
            vec![vec![1, 2], vec![3, 4]],
            vec![vec![5, 6], vec![7, 8]],
        ]),
        dim5: vec![vec![vec![vec![vec![1, 2, 3]], vec![vec![4, 5, 6]]]]],
    };
    db.insert(table_high_dim).values(&row).await.unwrap();

    let read = db.select(()).from(table_high_dim).one().await.unwrap();
    assert_eq!(read, row);
}

// Unlike `'{}'::smallint[]`, it arrives as one dimension of length 0.
#[tokio::test]
async fn an_empty_int2vector_is_an_empty_vec() {
    let db = connect("").await;

    let row: (Vec<i16>, Vec<i16>) = db
        .execute(sql!("select ''::int2vector, '1 2'::int2vector"))
        .rows()
        .one()
        .await
        .unwrap();

    assert_eq!(row, (vec![], vec![1, 2]));
}
