//! Updates that run on Postgres when awaited: rows affected without
//! `returning`, the updated rows decoded with it.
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
    note: Option<String>,
}

const USERS: &str =
    "create temporary table users (id integer primary key, name text not null, note text);
    insert into users values (1, 'John', 'first'), (2, 'Jane', null), (3, 'Jack', null);";

fn user(id: i32, name: &str, note: Option<&str>) -> User {
    User {
        id,
        name: name.to_owned(),
        note: note.map(str::to_owned),
    }
}

#[tokio::test]
async fn update_returns_the_rows_affected() {
    let db = connect(USERS).await;

    let affected = db
        .update(users)
        .set(users.note, Some("updated".to_owned()))
        .where_(gt(users.id, 1))
        .await
        .unwrap();

    assert_eq!(affected, 2);
    let selected = db
        .select(())
        .from(users)
        .order_by(users.id)
        .all()
        .await
        .unwrap();
    assert_eq!(
        selected,
        [
            user(1, "John", Some("first")),
            user(2, "Jane", Some("updated")),
            user(3, "Jack", Some("updated")),
        ]
    );
}

#[tokio::test]
async fn update_without_where_updates_every_row() {
    let db = connect(USERS).await;

    let affected = db.update(users).set(users.note, None).await.unwrap();

    assert_eq!(affected, 3);
}

#[tokio::test]
async fn update_returning_decodes_the_updated_rows() {
    let db = connect(USERS).await;

    let updated = db
        .update(users)
        .set(users.name, "Johnny")
        .set(users.note, None)
        .where_(eq(users.id, 1))
        .returning()
        .await
        .unwrap();

    assert_eq!(updated, [user(1, "Johnny", None)]);
}

#[tokio::test]
async fn update_returning_with_no_match_returns_no_rows() {
    let db = connect(USERS).await;

    let updated = db
        .update(users)
        .set(users.name, "Nobody")
        .where_(eq(users.id, 99))
        .returning()
        .await
        .unwrap();

    assert_eq!(updated, []);
}

#[tokio::test]
async fn update_sets_a_column_from_its_current_value_with_sql() {
    let db = connect(USERS).await;

    let updated = db
        .update(users)
        .set(users.name, sql!("{} || {}", users.name, "!"))
        .where_(eq(users.id, 2))
        .returning()
        .await
        .unwrap();

    assert_eq!(updated, [user(2, "Jane!", None)]);
}

#[tokio::test]
async fn update_with_an_empty_condition_changes_no_row() {
    let db = connect(USERS).await;
    let before = db.select(()).from(users).all().await.unwrap();
    let query = db.update(users).set(users.name, "Jane").where_(and([]));

    let error = query.clone().await.unwrap_err();
    assert!(matches!(error, Error::Query(QueryError::EmptyCondition)));

    // Postgres rejects the rendered text too, with and without `returning`.
    for (sql, _) in [query.to_sql(), query.returning().to_sql()] {
        let error = postgres_error(db.execute_raw(&sql, &["Jane".into()]).await.unwrap_err());
        assert_eq!(error.code(), Some(&SqlState::SYNTAX_ERROR));
    }

    assert_eq!(db.select(()).from(users).all().await.unwrap(), before);
}

#[tokio::test]
async fn a_comment_in_a_value_keeps_the_condition() {
    let db = connect(USERS).await;

    let affected = db
        .update(users)
        .set(users.name, sql!("'reset' -- the old name is wrong"))
        .where_(is_not_null(users.note))
        .await
        .unwrap();

    assert_eq!(affected, 1);
}
