//! Inserts that run on Postgres when awaited: rows affected without
//! `returning`, the inserted rows decoded into the struct with it.
//! Setup and isolation are described in `common/mod.rs`.

mod common;

use common::{connect, postgres_error};
use mizzle::prelude::*;
use mizzle::{ParamRef, QueryError};
use mizzle_postgres::tokio_postgres::error::SqlState;
use mizzle_postgres::{Database, Error};

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "users")]
struct User {
    #[column(primary_key)]
    id: i32,
    name: String,
    note: Option<String>,
}

const CREATE_USERS: &str =
    "create temporary table users (id integer primary key, name text not null, note text);";

fn user(id: i32, name: &str) -> User {
    User {
        id,
        name: name.to_owned(),
        note: None,
    }
}

#[tokio::test]
async fn insert_one_row_returns_one_row_affected() {
    let db = connect(CREATE_USERS).await;
    let john = User {
        note: Some("first".to_owned()),
        ..user(1, "John")
    };

    let affected = db.insert(users).values(&john).await.unwrap();

    assert_eq!(affected, 1);
    assert_eq!(db.select(()).from(users).all().await.unwrap(), [john]);
}

#[tokio::test]
async fn insert_many_rows_in_one_statement() {
    let db = connect(CREATE_USERS).await;
    let rows = vec![user(1, "John"), user(2, "Jane"), user(3, "Jack")];

    let affected = db.insert(users).values(&rows).await.unwrap();

    assert_eq!(affected, 3);
    let selected = db
        .select(())
        .from(users)
        .order_by(users.id)
        .all()
        .await
        .unwrap();
    assert_eq!(selected, rows);
}

#[tokio::test]
async fn insert_no_rows_skips_the_database() {
    // No table exists: a statement sent to Postgres would fail.
    let db = connect("").await;
    let rows: Vec<User> = Vec::new();

    assert_eq!(db.insert(users).values(&rows).await.unwrap(), 0);
    assert_eq!(
        db.insert(users).values(&rows).returning().await.unwrap(),
        []
    );
}

#[tokio::test]
async fn insert_returning_decodes_the_inserted_rows() {
    // A trigger fills `note`, so the returned rows differ from the input.
    let db = connect(
        "create temporary table users (id integer primary key, name text not null, note text);
        create function pg_temp.fill_note() returns trigger language plpgsql as $$
            begin new.note := 'from the database'; return new; end $$;
        create trigger fill_note before insert on users
            for each row execute function pg_temp.fill_note();",
    )
    .await;

    let returned = db
        .insert(users)
        .values(&[user(1, "John"), user(2, "Jane")])
        .returning()
        .await
        .unwrap();

    let filled = |row: User| User {
        note: Some("from the database".to_owned()),
        ..row
    };
    assert_eq!(returned, [filled(user(1, "John")), filled(user(2, "Jane"))]);
}

#[tokio::test]
async fn a_duplicate_primary_key_is_a_postgres_error() {
    let db = connect(CREATE_USERS).await;
    db.insert(users).values(&user(1, "John")).await.unwrap();

    let error = db.insert(users).values(&user(1, "Jane")).await.unwrap_err();

    let error = postgres_error(error);
    assert_eq!(error.code(), Some(&SqlState::UNIQUE_VIOLATION));
}

#[tokio::test]
async fn an_insert_runs_inside_tokio_spawn_and_a_send_handler() {
    // Fixed point 5, as `select.rs` checks it for selects.
    fn assert_send<T: Send>(_: &T) {}
    async fn handler(db: &Database, row: &User) -> Result<Vec<User>, Error> {
        db.insert(users).values(row).returning().await
    }

    let db = connect(CREATE_USERS).await;
    let task_db = db.clone();
    let task = tokio::spawn(async move { task_db.insert(users).values(&user(1, "John")).await });
    assert_eq!(task.await.unwrap().unwrap(), 1);

    let row = user(2, "Jane");
    let future = handler(&db, &row);
    assert_send(&future);
    assert_eq!(future.await.unwrap(), [row]);
}

#[tokio::test]
async fn a_partial_row_leaves_the_serial_id_to_the_database() {
    let db = connect(
        "create temporary table users (id serial primary key, name text not null, note text);",
    )
    .await;
    let rows = [
        PartialRow::new(users).set(users.name, "John"),
        PartialRow::new(users)
            .set(users.name, "Jane")
            .set(users.note, Some("second".to_owned())),
    ];

    let returned = db.insert(users).values(&rows).returning().await.unwrap();

    let jane = User {
        note: Some("second".to_owned()),
        ..user(2, "Jane")
    };
    assert_eq!(returned, [user(1, "John"), jane]);
}

#[tokio::test]
async fn returning_columns_decodes_into_a_tuple() {
    let db = connect(
        "create temporary table users (id serial primary key, name text not null, note text);",
    )
    .await;
    let rows = [
        PartialRow::new(users).set(users.name, "John"),
        PartialRow::new(users).set(users.name, "Jane"),
    ];

    let returned: Vec<(i32, String)> = db
        .insert(users)
        .values(&rows)
        .returning_columns((users.id, users.name))
        .await
        .unwrap();

    assert_eq!(returned, [(1, "John".to_owned()), (2, "Jane".to_owned())]);
}

#[tokio::test]
async fn returning_columns_with_no_rows_skips_the_database() {
    let db = connect("").await;
    let rows: Vec<User> = Vec::new();

    let returned = db
        .insert(users)
        .values(&rows)
        .returning_columns((users.id,))
        .await
        .unwrap();

    assert_eq!(returned, []);
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "accounts")]
struct Account {
    #[column(primary_key)]
    id: i32,
    email: String,
    version: i32,
    archived_version: i32,
}

fn account(id: i32, version: i32, archived_version: i32) -> Account {
    Account {
        id,
        email: "john@example.com".to_owned(),
        version,
        archived_version,
    }
}

#[tokio::test]
async fn target_where_picks_a_partial_unique_index() {
    // The predicate compares two columns: Postgres matches it against the
    // index when it plans the statement, which a `$n` parameter defeats
    // once the cached statement switches to a generic plan (decision #41). For
    // one with a value, see `inline_params.rs`.
    let db = connect(
        "create temporary table accounts (id integer primary key, email text not null, version integer not null, archived_version integer not null);
        create unique index on accounts (email) where version > archived_version;",
    )
    .await;
    db.insert(accounts)
        .values(&[account(1, 1, 1), account(2, 2, 1)])
        .await
        .unwrap();

    for id in 3..10 {
        let affected = db
            .insert(accounts)
            .values(&account(id, 3, 1))
            .on_conflict_do_nothing(
                DoNothing::target(accounts.email)
                    .target_where(gt(accounts.version, accounts.archived_version)),
            )
            .await
            .unwrap();
        assert_eq!(affected, 0);
    }

    let ids = db.select((accounts.id,)).from(accounts);
    let ids = ids.order_by(accounts.id).all().await.unwrap();
    assert_eq!(ids, [(1,), (2,)]);
}

#[tokio::test]
async fn upsert_with_an_empty_set_where_changes_no_row() {
    let db = connect(CREATE_USERS).await;
    db.insert(users).values(&user(1, "John")).await.unwrap();
    let query = db
        .insert(users)
        .values(&user(1, "Jane"))
        .on_conflict_do_update(
            DoUpdate::target(users.id)
                .set(users.name, excluded(users.name))
                .set_where(and([])),
        );

    let error = query.clone().await.unwrap_err();
    assert!(matches!(error, Error::Query(QueryError::EmptyCondition)));

    // Postgres rejects the rendered text too, with and without `returning`.
    for (sql, params) in [query.to_sql(), query.returning().to_sql()] {
        let params: Vec<ParamRef<'_>> = params.iter().map(ParamRef::from).collect();
        let error = postgres_error(db.execute_raw(&sql, &params).await.unwrap_err());
        assert_eq!(error.code(), Some(&SqlState::SYNTAX_ERROR));
    }

    assert_eq!(
        db.select(()).from(users).all().await.unwrap(),
        [user(1, "John")]
    );
}
