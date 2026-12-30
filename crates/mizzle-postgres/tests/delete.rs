//! Deletes that run on Postgres when awaited: rows affected without
//! `returning`, the deleted rows decoded with it.
//! Setup and isolation are described in `common/mod.rs`.

mod common;

use common::{connect, postgres_error};
use mizzle::QueryError;
use mizzle::prelude::*;
use mizzle_postgres::Error;
use mizzle_postgres::tokio_postgres::error::SqlState;

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "users")]
struct User {
    #[column(primary_key)]
    id: i32,
    name: String,
}

const USERS: &str = "create temporary table users (id integer primary key, name text not null);
    insert into users values (1, 'John'), (2, 'Jane'), (3, 'Jack');";

fn user(id: i32, name: &str) -> User {
    User {
        id,
        name: name.to_owned(),
    }
}

#[tokio::test]
async fn delete_returns_the_rows_affected() {
    let db = connect(USERS).await;

    let affected = db.delete(users).where_(gt(users.id, 1)).await.unwrap();

    assert_eq!(affected, 2);
    assert_eq!(
        db.select(()).from(users).all().await.unwrap(),
        [user(1, "John")]
    );
}

#[tokio::test]
async fn delete_without_where_deletes_every_row() {
    let db = connect(USERS).await;

    let affected = db.delete(users).await.unwrap();

    assert_eq!(affected, 3);
    assert_eq!(db.select(()).from(users).all().await.unwrap(), []);
}

#[tokio::test]
async fn delete_returning_decodes_the_deleted_rows() {
    let db = connect(USERS).await;

    let deleted = db
        .delete(users)
        .where_(gt(users.id, 1))
        .returning()
        .await
        .unwrap();

    assert_eq!(deleted.len(), 2);
    assert!(deleted.contains(&user(2, "Jane")));
    assert!(deleted.contains(&user(3, "Jack")));
}

#[tokio::test]
async fn delete_returning_with_no_match_returns_no_rows() {
    let db = connect(USERS).await;

    let deleted = db
        .delete(users)
        .where_(eq(users.id, 99))
        .returning()
        .await
        .unwrap();

    assert_eq!(deleted, []);
}

#[tokio::test]
async fn delete_with_an_empty_condition_deletes_no_row() {
    let db = connect(USERS).await;
    let query = db.delete(users).where_(and([]));

    let error = query.clone().await.unwrap_err();
    assert!(matches!(error, Error::Query(QueryError::EmptyCondition)));

    // Postgres rejects the rendered text too, with and without `returning`.
    for (sql, _) in [query.to_sql(), query.returning().to_sql()] {
        let error = postgres_error(db.execute_raw(&sql, &[]).await.unwrap_err());
        assert_eq!(error.code(), Some(&SqlState::SYNTAX_ERROR));
    }

    assert_eq!(db.select(()).from(users).all().await.unwrap().len(), 3);
}
