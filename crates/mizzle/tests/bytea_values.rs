//! `bytea` values without a database: a `Vec<u8>` becomes `Value::Bytes`
//! and reads back from `ValueRef::Bytes`.

use mizzle::prelude::*;
use mizzle::{FromValue, FromValueError, IntoValue, ValueRef};

#[test]
fn bytes_are_bytea_values() {
    assert_eq!(
        vec![0_u8, 1, 255].into_value(),
        Value::Bytes(vec![0, 1, 255])
    );
    assert_eq!(
        Vec::<u8>::from_value(ValueRef::Bytes(&[0, 1, 255])),
        Ok(vec![0, 1, 255])
    );
}

#[test]
fn bytes_read_only_bytea_columns() {
    assert_eq!(
        Vec::<u8>::from_value(ValueRef::Text("abc")),
        Err(FromValueError::WrongType {
            expected: "bytea",
            found: "text"
        })
    );
    assert_eq!(
        Vec::<u8>::from_value(ValueRef::Null),
        Err(FromValueError::UnexpectedNull)
    );
    assert_eq!(Option::<Vec<u8>>::from_value(ValueRef::Null), Ok(None));
}

#[derive(Table)]
#[table(name = "files")]
struct File {
    id: i32,
    data: Vec<u8>,
}

#[test]
fn bytes_are_a_query_parameter() {
    let (sql, params) = select(())
        .from(files)
        .where_(eq(files.data, b"abc".to_vec()))
        .to_sql();

    assert_eq!(
        sql,
        r#"select "id", "data" from "files" where "files"."data" = $1"#
    );
    assert_eq!(params, [Value::Bytes(b"abc".to_vec())]);
}
