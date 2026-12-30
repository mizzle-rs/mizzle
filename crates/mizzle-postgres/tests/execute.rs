//! `db.execute(sql!(..))` on Postgres: a query written by hand.

mod common;

use mizzle::QueryError;
use mizzle::prelude::*;
use mizzle_postgres::{Database, Error};

/// The fields in another order than the columns of `CREATE_USERS`.
#[derive(Debug, PartialEq, Table)]
#[table(name = "users")]
struct User {
    email: String,
    name: String,
    id: i32,
}

const CREATE_USERS: &str = "
    create temporary table users (id integer primary key, name text not null, email text not null);
    insert into users values (1, 'John', 'john@example.com'), (2, 'Jane', 'jane@example.com');
";

async fn connect() -> Database {
    common::connect(CREATE_USERS).await
}

#[tokio::test]
async fn awaiting_returns_the_number_of_rows() {
    let db = connect().await;

    let updated = db
        .execute(sql!("update {} set name = {}", users, "Jack"))
        .await
        .unwrap();
    let created = db.execute(sql!("create temporary table notes (id integer)"));

    assert_eq!(updated, 2);
    assert_eq!(created.await.unwrap(), 0);
}

#[tokio::test]
async fn select_star_fills_a_struct_by_name() {
    let db = connect().await;

    let jane: User = db
        .execute(sql!("select * from {} where {}", users, eq(users.id, 2)))
        .rows()
        .one()
        .await
        .unwrap();

    let expected = User {
        email: "jane@example.com".to_owned(),
        name: "Jane".to_owned(),
        id: 2,
    };
    assert_eq!(jane, expected);
}

// The example of `Session::execute`.
#[tokio::test]
async fn sql_that_the_builders_do_not_have() {
    let db = connect().await;

    let sample: Vec<User> = db
        .execute(sql!(
            "select * from {} tablesample system ({})",
            users,
            100.0_f32
        ))
        .rows()
        .await
        .unwrap();

    assert_eq!(sample.len(), 2);
}

#[tokio::test]
async fn a_write_returns_its_rows() {
    let db = connect().await;

    let deleted: Option<(i32,)> = db
        .execute(sql!("delete from users where id = {} returning id", 1))
        .rows()
        .optional()
        .await
        .unwrap();

    assert_eq!(deleted, Some((1,)));
    assert_eq!(db.count(users).await.unwrap(), 1);
}

#[tokio::test]
async fn a_hostile_string_is_a_value() {
    let db = connect().await;
    let hostile = "'; drop table users; --";

    let found: Vec<(i32,)> = db
        .execute(sql!("select id from users where name = {}", hostile))
        .rows()
        .await
        .unwrap();

    assert_eq!(found, []);
    assert_eq!(db.count(users).await.unwrap(), 2);
}

#[tokio::test]
async fn a_transaction_undoes_an_executed_query() {
    let db = connect().await;

    let tx = db.begin().await.unwrap();
    tx.execute(sql!("delete from {}", users)).await.unwrap();
    tx.rollback().await.unwrap();

    assert_eq!(db.count(users).await.unwrap(), 2);
}

#[tokio::test]
async fn an_executed_query_is_send() {
    let db = connect().await;

    let count = tokio::spawn(async move {
        let query = sql!("select count(*) from {}", users);
        db.execute(query).rows::<(i64,)>().one().await
    });

    let count: Result<(i64,), Error> = count.await.unwrap();
    assert_eq!(count.unwrap(), (2,));
}

#[tokio::test]
async fn a_tuple_with_more_values_than_columns_is_refused() {
    let db = connect().await;

    // Without a row in the result too, so the mistake does not wait for data.
    for query in [sql!("select 1"), sql!("select 1 where false")] {
        let error = db.execute(query).rows::<(i32, i32)>().await.unwrap_err();
        assert_eq!(
            error.to_string(),
            "too few columns: a row is read from at least 2, and the query returns 1"
        );
    }
    let one_value: Vec<(i32,)> = db.execute(sql!("select 1, 2")).rows().await.unwrap();
    assert_eq!(one_value, [(1,)]);
}

#[tokio::test]
async fn a_write_that_returns_too_few_columns_does_not_run() {
    let db = connect().await;

    let delete = sql!("delete from {}", users);
    let error = db.execute(delete).rows::<(i32,)>().await.unwrap_err();

    let expected = QueryError::TooFewColumns {
        returned: 0,
        needed: 1,
    };
    assert!(
        matches!(error, Error::Query(refused) if refused == expected),
        "{error:?}"
    );
    assert_eq!(db.count(users).await.unwrap(), 2);
}

#[tokio::test]
async fn a_write_that_lacks_a_column_of_a_struct_does_not_run() {
    let db = connect().await;

    for (query, missing) in [
        (sql!("delete from {} returning id, email", users), "name"),
        (sql!("delete from {}", users), "email"),
    ] {
        let error = db.execute(query).rows::<User>().await.unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("cannot decode column `{missing}`: the query returned no column of this name")
        );
        assert_eq!(db.count(users).await.unwrap(), 2);
    }
}

#[derive(Debug, PartialEq, Table)]
#[table(subquery, name = "same_ids")]
struct SameId {
    id: i32,
    #[column(name = "id")]
    same_id: i32,
}

#[tokio::test]
async fn two_fields_of_a_struct_read_one_column() {
    let db = connect().await;

    let query = sql!("select id from {} where {}", users, eq(users.id, 1));
    let row: SameId = db.execute(query).rows().one().await.unwrap();

    assert_eq!(row, SameId { id: 1, same_id: 1 });
}

// A struct reads by name, so its error can name the column.
#[tokio::test]
async fn a_struct_names_the_column_that_is_missing() {
    let db = connect().await;

    // Without a row in the result too, so the mistake does not wait for data.
    for query in [
        sql!("select id, name from {}", users),
        sql!("select id, name from {} where false", users),
    ] {
        let error = db.execute(query).rows::<User>().await.unwrap_err();
        assert_eq!(
            error.to_string(),
            "cannot decode column `email`: the query returned no column of this name"
        );
    }
}
