//! `bytea` columns on Postgres, read and written as `Vec<u8>`. Setup and
//! isolation are described in `common/mod.rs`.

mod common;

use common::{connect, postgres_error};
use mizzle::prelude::*;

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "files")]
struct File {
    id: i32,
    data: Vec<u8>,
    thumbnail: Option<Vec<u8>>,
}

const CREATE_FILES: &str = "create temporary table files (
    id integer primary key,
    data bytea not null,
    thumbnail bytea
);";

fn file() -> File {
    File {
        id: 1,
        data: vec![0, 1, 2, 0xfe, 0xff],
        thumbnail: None,
    }
}

#[tokio::test]
async fn bytea_values_round_trip() {
    let db = connect(CREATE_FILES).await;
    let empty = File {
        id: 2,
        data: Vec::new(),
        thumbnail: Some(b"png".to_vec()),
    };

    db.insert(files)
        .values(&[file(), empty.clone()])
        .await
        .unwrap();
    let rows = db
        .select(())
        .from(files)
        .order_by(files.id)
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [file(), empty]);
}

#[tokio::test]
async fn postgres_prints_the_same_bytes() {
    let db = connect(CREATE_FILES).await;
    db.insert(files).values(&file()).await.unwrap();

    let text: Vec<(String,)> = db
        .query_raw("select encode(data, 'hex') from files", &[])
        .await
        .unwrap();

    assert_eq!(text, [("000102feff".to_owned(),)]);
}

#[tokio::test]
async fn a_bytea_column_compares_with_a_value() {
    let db = connect(CREATE_FILES).await;
    let other = File {
        id: 2,
        data: b"other".to_vec(),
        thumbnail: None,
    };
    db.insert(files)
        .values(&[file(), other.clone()])
        .await
        .unwrap();

    let rows = db
        .select(())
        .from(files)
        .where_(eq(files.data, b"other".to_vec()))
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [other]);
}

#[tokio::test]
async fn a_bytea_parameter_for_a_text_column_is_a_postgres_error() {
    let db = connect("create temporary table notes (body text not null);").await;

    let error = db
        .query_raw::<(String,)>(
            "select body from notes where body = $1",
            &[(&b"abc".to_vec().into_value()).into()],
        )
        .await
        .unwrap_err();

    let error = postgres_error(error);
    let message = error.to_string();
    assert!(
        message.contains("Vec<u8>") && message.contains("Postgres type `text`"),
        "{message}"
    );
}
