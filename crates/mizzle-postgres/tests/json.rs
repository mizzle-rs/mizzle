//! `json` and `jsonb` columns on Postgres, read and written as
//! `serde_json::Value`. Setup and isolation are described in `common/mod.rs`.

mod common;

use common::{assert_postgres_error, connect};
use mizzle::prelude::*;
use serde_json::json;

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "docs")]
struct Doc {
    id: i32,
    body: serde_json::Value,
    meta: Option<serde_json::Value>,
}

const CREATE_DOCS: &str = "create temporary table docs (
    id integer primary key,
    body json not null,
    meta jsonb
);";

fn tom() -> Doc {
    Doc {
        id: 1,
        body: json!({ "name": "Tom", "tags": ["a", "b"], "age": 75 }),
        meta: Some(json!({ "name": "Pete", "nested": { "ok": true, "n": 1.5 } })),
    }
}

#[tokio::test]
async fn json_and_jsonb_values_round_trip() {
    let db = connect(CREATE_DOCS).await;

    let inserted = db.insert(docs).values(&tom()).returning().await.unwrap();
    let selected = db.select(()).from(docs).all().await.unwrap();

    assert_eq!(inserted, [tom()]);
    assert_eq!(selected, [tom()]);
}

#[tokio::test]
async fn postgres_reads_the_stored_json() {
    let db = connect(CREATE_DOCS).await;
    db.insert(docs).values(&tom()).await.unwrap();

    let names: Vec<(String, String, bool)> = db
        .query_raw(
            "select body->>'name', meta->>'name', (meta->'nested'->>'ok')::boolean from docs",
            &[],
        )
        .await
        .unwrap();

    assert_eq!(names, [("Tom".to_owned(), "Pete".to_owned(), true)]);
}

#[tokio::test]
async fn json_null_is_stored_as_a_value_and_none_as_sql_null() {
    let db = connect(CREATE_DOCS).await;
    let json_null = Doc {
        id: 1,
        body: json!(null),
        meta: Some(json!(null)),
    };
    let sql_null = Doc {
        id: 2,
        meta: None,
        ..json_null.clone()
    };
    db.insert(docs)
        .values(&[json_null.clone(), sql_null.clone()])
        .await
        .unwrap();

    let nulls: Vec<(i32, bool)> = db
        .query_raw("select id, meta is null from docs order by id", &[])
        .await
        .unwrap();
    let rows = db
        .select(())
        .from(docs)
        .order_by(docs.id)
        .all()
        .await
        .unwrap();

    assert_eq!(nulls, [(1, false), (2, true)]);
    assert_eq!(rows, [json_null, sql_null]);
}

#[tokio::test]
async fn a_jsonb_column_compares_with_a_value() {
    let db = connect(CREATE_DOCS).await;
    let other = Doc {
        id: 2,
        meta: Some(json!([1, 2])),
        ..tom()
    };
    db.insert(docs)
        .values(&[tom(), other.clone()])
        .await
        .unwrap();

    let rows = db
        .select(())
        .from(docs)
        .where_(eq(docs.meta, Some(json!([1, 2]))))
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [other]);
}

#[tokio::test]
async fn a_json_parameter_for_a_text_column_is_a_postgres_error() {
    let db = connect("create temporary table notes (body text not null);").await;

    let error = db
        .query_raw::<(String,)>(
            "select body from notes where body = $1",
            &[(&json!("hi").into_value()).into()],
        )
        .await
        .unwrap_err();

    assert_postgres_error(
        error,
        "cannot bind a `json` value to a parameter of Postgres type `text`",
    );
}
