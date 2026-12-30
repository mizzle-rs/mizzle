//! What [`Error::Postgres`] says: the problem and the failed SQL, without the
//! row values that Postgres and the caller know.
//! Setup and isolation are described in `common/mod.rs`.

mod common;

use std::error::Error as _;

use common::{connect, postgres_error};
use mizzle::prelude::*;
use mizzle_postgres::tokio_postgres;
use mizzle_postgres::tokio_postgres::error::SqlState;
use mizzle_postgres::{Database, Error};

#[derive(Debug, Table)]
#[table(name = "users")]
struct User {
    #[column(primary_key)]
    id: i32,
    email: String,
}

const CREATE_USERS: &str = "
    create temporary table users (id integer primary key, email text not null unique);
    insert into users values (1, 'ada@example.com');";

/// Inserts an email address that is taken.
async fn insert_taken_email(db: &Database) -> Result<u64, Error> {
    let ada = User {
        id: 2,
        email: "ada@example.com".to_owned(),
    };
    db.insert(users).values(&ada).await
}

#[tokio::test]
async fn the_message_is_postgres_message_and_the_sql_without_row_values() {
    let db = connect(CREATE_USERS).await;

    let error = insert_taken_email(&db).await.unwrap_err();

    assert_eq!(
        error.to_string(),
        "duplicate key value violates unique constraint \"users_email_key\" \
         (failed query: insert into \"users\" (\"id\", \"email\") values ($1, $2))"
    );
}

#[tokio::test]
async fn the_parts_of_the_error_are_available_in_code() {
    let db = connect(CREATE_USERS).await;

    let error = postgres_error(insert_taken_email(&db).await.unwrap_err());

    assert_eq!(
        error.sql(),
        r#"insert into "users" ("id", "email") values ($1, $2)"#
    );
    assert_eq!(error.code(), Some(&SqlState::UNIQUE_VIOLATION));
    let db_error = error.as_db_error().unwrap();
    assert_eq!(db_error.constraint(), Some("users_email_key"));
    assert_eq!(
        db_error.detail(),
        Some("Key (email)=(ada@example.com) already exists.")
    );
}

#[tokio::test]
async fn the_source_is_the_whole_tokio_postgres_error() {
    let db = connect(CREATE_USERS).await;

    let error = insert_taken_email(&db).await.unwrap_err();

    let source = error.source().unwrap();
    let source = source.downcast_ref::<tokio_postgres::Error>().unwrap();
    assert!(source.as_db_error().unwrap().detail().is_some());
}

#[tokio::test]
async fn an_error_while_rows_arrive_names_the_sql() {
    let db = connect("").await;
    let sql = "select 1 / (3 - n) from generate_series(1, 3) as n";

    let error = db.query_raw::<(i32,)>(sql, &[]).await.unwrap_err();

    assert_eq!(
        error.to_string(),
        format!("division by zero (failed query: {sql})")
    );
}

#[tokio::test]
async fn an_error_found_before_sending_says_its_cause() {
    let db = connect(CREATE_USERS).await;
    let sql = "delete from users where id = $1";

    let error = db
        .execute_raw(sql, &[(&Value::I64(1)).into()])
        .await
        .unwrap_err();

    assert_eq!(
        error.to_string(),
        format!(
            "error serializing parameter 0: cannot convert between the Rust type `i64` \
             and the Postgres type `int4` (failed query: {sql})"
        )
    );
    assert_eq!(postgres_error(error).code(), None);
}

#[tokio::test]
async fn a_failed_commit_names_its_sql() {
    let db = connect(CREATE_USERS).await;
    let tx = db.begin().await.unwrap();
    tx.execute_raw("select 1 / 0", &[]).await.unwrap_err();

    let error = tx.commit().await.unwrap_err();

    assert_eq!(
        error.to_string(),
        "current transaction is aborted, commands ignored until end of transaction block \
         (failed query: select 1; commit)"
    );
}
