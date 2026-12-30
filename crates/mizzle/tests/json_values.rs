//! JSON values without a database: a `serde_json::Value` becomes
//! `Value::Json`, its JSON text, and reads back from `ValueRef::Json`, the
//! text of a `json` or `jsonb` column.
#![cfg(feature = "serde_json")]

use mizzle::prelude::*;
use mizzle::{FromValue, FromValueError, IntoValue, ValueRef};
use serde_json::json;

#[test]
fn a_json_value_is_its_json_text() {
    assert_eq!(
        json!(["foo", "bar"]).into_value(),
        Value::Json(r#"["foo","bar"]"#.to_owned())
    );
    assert_eq!(
        serde_json::Value::from_value(ValueRef::Json(r#"{"name": "Tom", "age": 75}"#)),
        Ok(json!({ "name": "Tom", "age": 75 }))
    );
}

#[test]
fn a_json_string_and_a_json_number_stay_apart() {
    // The values of Drizzle's `issue #5485`, common-pt1.ts:2674.
    assert_eq!(
        json!("0.1").into_value(),
        Value::Json(r#""0.1""#.to_owned())
    );
    assert_eq!(json!(0.1).into_value(), Value::Json("0.1".to_owned()));
}

#[test]
fn json_null_is_a_value_and_sql_null_is_none() {
    assert_eq!(json!(null).into_value(), Value::Json("null".to_owned()));
    assert_eq!(None::<serde_json::Value>.into_value(), Value::Null);
    assert_eq!(
        Option::<serde_json::Value>::from_value(ValueRef::Json("null")),
        Ok(Some(serde_json::Value::Null))
    );
    assert_eq!(
        Option::<serde_json::Value>::from_value(ValueRef::Null),
        Ok(None)
    );
}

#[test]
fn json_reads_only_json_columns() {
    assert_eq!(
        serde_json::Value::from_value(ValueRef::Text("[1]")),
        Err(FromValueError::WrongType {
            expected: "json",
            found: "text"
        })
    );
    assert_eq!(
        serde_json::Value::from_value(ValueRef::Null),
        Err(FromValueError::UnexpectedNull)
    );
}

#[test]
fn malformed_json_text_is_invalid() {
    let error = serde_json::Value::from_value(ValueRef::Json("{")).unwrap_err();
    assert!(matches!(error, FromValueError::Invalid(_)), "{error:?}");
}

#[derive(Table)]
#[table(name = "docs")]
struct Doc {
    id: i32,
    body: serde_json::Value,
}

#[test]
fn a_json_value_is_a_query_parameter() {
    let (sql, params) = select(())
        .from(docs)
        .where_(eq(docs.body, json!({ "a": 1 })))
        .to_sql();

    assert_eq!(
        sql,
        r#"select "id", "body" from "docs" where "docs"."body" = $1"#
    );
    assert_eq!(params, [Value::Json(r#"{"a":1}"#.to_owned())]);
}
