//! The most parameters that Postgres takes in one query, and the two ways
//! around the limit that the docs of `values` and `in_array` name.

mod common;

use common::connect;
use mizzle::QueryError;
use mizzle::prelude::*;
use mizzle_postgres::Error;

const MAX_PARAMETERS: usize = 65_535;

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "numbers")]
struct Number {
    id: i32,
}

const CREATE_NUMBERS: &str = "create temporary table numbers (id integer not null)";

fn numbers_up_to(count: usize) -> Vec<Number> {
    (1..).take(count).map(|id| Number { id }).collect()
}

#[tokio::test]
async fn postgres_takes_as_many_parameters_as_the_limit() {
    let db = connect(CREATE_NUMBERS).await;
    let rows = numbers_up_to(MAX_PARAMETERS + 1);

    let inserted = db.insert(numbers).values(&rows[..MAX_PARAMETERS]).await;
    assert_eq!(inserted.unwrap(), 65_535);

    let error = db.insert(numbers).values(&rows).await.unwrap_err();
    assert!(
        matches!(
            error,
            Error::Query(QueryError::TooManyParameters { count: 65_536 })
        ),
        "{error:?}"
    );
    assert_eq!(db.count(numbers).await.unwrap(), 65_535);
}

#[tokio::test]
async fn a_longer_list_fits_in_chunks_or_in_one_array() {
    let db = connect(CREATE_NUMBERS).await;
    let rows = numbers_up_to(70_000);

    let tx = db.begin().await.unwrap();
    for chunk in rows.chunks(10_000) {
        tx.insert(numbers).values(chunk).await.unwrap();
    }
    tx.commit().await.unwrap();

    let ids: Vec<i32> = rows.iter().map(|row| row.id).collect();
    let is_listed = sql!("{} = any({})", numbers.id, ids);
    let found = db.count(numbers).where_(is_listed).await.unwrap();
    assert_eq!(found, 70_000);
}
