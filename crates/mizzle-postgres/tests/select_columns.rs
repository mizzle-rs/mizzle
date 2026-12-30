//! Selects that list their columns, run on Postgres: each row decodes into a
//! tuple of values, `None` for a column of a table an outer join left
//! empty. Setup and isolation are described in `common/mod.rs`.

mod common;

use std::sync::Arc;

use common::connect;
use mizzle::QueryError;
use mizzle::prelude::*;
use mizzle_postgres::Error;

#[derive(Debug, Clone, Copy, PartialEq, IntoValue, FromValue)]
struct UserId(i32);

#[derive(Debug, PartialEq, Table)]
#[table(name = "users")]
struct User {
    id: UserId,
    name: String,
    city_id: Option<i32>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "cities")]
struct City {
    id: i32,
    name: String,
    state: Option<String>,
}

/// John lives in Paris, Jane has no city, and nobody lives in London.
const SETUP: &str = "
    create temporary table cities (id integer primary key, name text not null, state text);
    create temporary table users (id integer primary key, name text not null, city_id integer);
    insert into cities values (1, 'Paris', 'IDF'), (2, 'London', null);
    insert into users values (1, 'John', 1), (2, 'Jane', null);
";

fn text(value: &str) -> String {
    value.to_owned()
}

#[tokio::test]
async fn columns_of_one_table_decode_into_a_tuple() {
    let db = connect(SETUP).await;

    let rows = db
        .select((users.name, users.id))
        .from(users)
        .where_(eq(users.name, "John"))
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [(text("John"), UserId(1))]);
}

#[tokio::test]
async fn clauses_after_the_list_apply_to_the_query() {
    let db = connect(SETUP).await;

    let rows = db
        .select((users.name, cities.name))
        .from(users)
        .left_join(cities, eq(users.city_id, cities.id))
        .where_(gt(users.id, UserId(0)))
        .order_by(desc(users.id))
        .limit(1)
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [(text("Jane"), None)]);
}

#[tokio::test]
async fn a_full_join_reads_the_columns_of_both_tables_as_options() {
    let db = connect(SETUP).await;

    let rows = db
        .select((users.id, cities.name, cities.state))
        .from(users)
        .full_join(cities, eq(users.city_id, cities.id))
        .order_by((users.id, cities.id))
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [
            (Some(UserId(1)), Some(text("Paris")), Some(text("IDF"))),
            (Some(UserId(2)), None, None),
            (None, Some(text("London")), None),
        ]
    );
}

#[tokio::test]
async fn one_and_optional_return_a_tuple() {
    let db = connect(SETUP).await;
    let name_of = |id| {
        db.select((users.name,))
            .from(users)
            .where_(eq(users.id, UserId(id)))
    };

    assert_eq!(name_of(1).one().await.unwrap(), (text("John"),));
    assert_eq!(name_of(9).optional().await.unwrap(), None);
    let error = name_of(9).one().await.unwrap_err();
    assert!(matches!(error, Error::Query(QueryError::NoRow)), "{error}");
}

#[tokio::test]
async fn an_expression_that_is_null_after_an_outer_join_needs_an_option() {
    let db = connect(SETUP).await;

    let error = db
        .select((users.id, sql!(String, "upper({})", cities.name)))
        .from(users)
        .left_join(cities, eq(users.city_id, cities.id))
        .all()
        .await
        .unwrap_err();

    assert_eq!(
        error.to_string(),
        "cannot decode column `upper`: unexpected NULL, decode a nullable column into `Option<_>`"
    );
}

// Jane has no city, so the comparison is `NULL` for her row.
#[tokio::test]
async fn a_listed_condition_that_is_null_needs_an_option() {
    let db = connect(SETUP).await;
    let lives_in_paris = || eq(users.city_id, Some(1));

    let error = db
        .select((users.id, lives_in_paris()))
        .from(users)
        .all()
        .await
        .unwrap_err();
    assert!(error.to_string().contains("unexpected NULL"), "{error}");

    let rows = db
        .select((users.id, sql!(Option<bool>, "{}", lives_in_paris())))
        .from(users)
        .order_by(users.id)
        .all()
        .await
        .unwrap();
    assert_eq!(rows, [(UserId(1), Some(true)), (UserId(2), None)]);
}

#[tokio::test]
async fn a_select_with_columns_runs_in_a_spawned_task() {
    let db = Arc::new(connect(SETUP).await);

    let rows = tokio::spawn(async move { db.select((cities.id,)).from(cities).all().await })
        .await
        .unwrap()
        .unwrap();

    assert_eq!(rows.len(), 2);
}
