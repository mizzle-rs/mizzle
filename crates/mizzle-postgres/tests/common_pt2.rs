//! Cases ported from Drizzle's `integration-tests/tests/pg/common-pt2.ts`.

mod common;
mod one_list_of_rows;

use common::{assert_postgres_error, connect, postgres_error};
use jiff::civil::{Date, DateTime, date, time};
use jiff::tz::{Offset, offset};
use jiff::{SignedDuration, Timestamp};
use mizzle::prelude::*;
use mizzle::{ColumnList, Numeric, TimeTz};
use mizzle_postgres::tokio_postgres::error::SqlState;
use mizzle_postgres::{Database, Error, Transaction, TransactionOptions};
use one_list_of_rows::read_as_one_list;
use serde_json::json;

/// Creates Drizzle's `users` table with `verified`, `jsonb` and
/// `created_at` under `"mySchema".name`, in a transaction that is never
/// committed, as in `my_schema_update_with_returning_partial`.
fn create_my_schema_users_with_created_at(name: &str) -> String {
    format!(
        r#"begin;
        create schema "mySchema";
        create table "mySchema".{name} (
            id serial primary key,
            name text not null,
            verified boolean not null default false,
            jsonb jsonb,
            created_at timestamptz not null default now()
        );"#
    )
}

/// Drizzle's `expectRecentTime`: `value` lies between `since` and now,
/// give or take `margin_ms` for clocks that differ.
fn assert_recent_time(value: Timestamp, since: Timestamp, margin_ms: i64) {
    let margin = SignedDuration::from_millis(margin_ms);
    assert!(value >= since - margin, "{value} is before {since}");
    assert!(
        value <= Timestamp::now() + margin,
        "{value} is in the future"
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema", name = "users_4", ident = my_schema_users_4)]
struct MySchemaUser4 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_120", ident = users_120)]
struct User120 {
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_21", ident = users_21)]
struct User21 {
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "pagination_1", ident = pagination_1)]
struct Pagination1 {
    id: i32,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "pagination_2", ident = pagination_2)]
struct Pagination2 {
    id: i32,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "pagination_3", ident = pagination_3)]
struct Pagination3 {
    id: i32,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_1070", ident = users_1070)]
struct User1070 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "sessions_0", ident = sessions_0)]
struct Session0 {
    #[column(primary_key)]
    id: i32,
    #[column(name = "userId")]
    user_id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_error_wrap", ident = users_error_wrap)]
struct UserErrorWrap {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema", name = "users_2", ident = my_schema_users_2)]
struct MySchemaUser2 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema", name = "users_3", ident = my_schema_users_3)]
struct MySchemaUser3 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

/// Drizzle's `cities_1` and `cities_2`, the same table in two tests.
#[derive(Debug, PartialEq, Table)]
#[table(name = "cities_1", ident = cities_1)]
struct City1 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "cities_2", ident = cities_2)]
struct City2 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users2_2", ident = users2_2)]
struct User2 {
    #[column(primary_key)]
    id: i32,
    name: String,
    city_id: Option<i32>,
}

// integration-tests/tests/pg/common-pt2.ts:93. Drizzle throws when the columns
// of the sides are in another order. Here that does not compile (trybuild case
// `set_operator_different_rows`).
#[tokio::test]
async fn set_operations_mixed_from_query_builder_with_subquery() {
    let db = connect(
        "create temporary table cities_1 (id serial primary key, name text not null);
        insert into cities_1 values (1, 'New York'), (2, 'London'), (3, 'Tampa');",
    )
    .await;
    let sq = cities_1.alias::<Sq>();
    let after_first = db.select(()).from(cities_1).where_(gt(cities_1.id, 1));

    let result = db
        .select(())
        .from(cities_1)
        .except(
            db.select(())
                .from(after_first.as_(sq))
                .union_all(db.select(()).from(cities_1).where_(eq(cities_1.id, 2))),
        )
        .all()
        .await
        .unwrap();

    assert_eq!(
        result,
        [City1 {
            id: 1,
            name: "New York".to_owned(),
        }]
    );
}

// integration-tests/tests/pg/common-pt2.ts:164. The last side lists its
// columns, because a whole city reads as a struct. The wrong order of columns
// does not compile, as above.
#[tokio::test]
async fn set_operations_mixed_all_as_function() {
    let db = connect(
        "create temporary table cities_2 (id serial primary key, name text not null);
        create temporary table users2_2 (
            id serial primary key,
            name text not null,
            city_id integer
        );
        insert into cities_2 values (1, 'New York'), (2, 'London'), (3, 'Tampa');
        insert into users2_2 values
            (1, 'John', 1), (2, 'Jane', 2), (3, 'Jack', 3), (4, 'Peter', 3),
            (5, 'Ben', 2), (6, 'Jill', 1), (7, 'Mary', 2), (8, 'Sally', 1);",
    )
    .await;
    let names = || db.select((users2_2.id, users2_2.name)).from(users2_2);

    let result = names()
        .where_(eq(users2_2.id, 1))
        .union(
            names()
                .where_(gte(users2_2.id, 5))
                .except(names().where_(eq(users2_2.id, 7))),
        )
        .union(
            db.select((cities_2.id, cities_2.name))
                .from(cities_2)
                .where_(gt(cities_2.id, 1)),
        )
        .order_by(asc(sql!(i32, "id")))
        .all()
        .await
        .unwrap();

    let expected = [
        (1, "John"),
        (2, "London"),
        (3, "Tampa"),
        (5, "Ben"),
        (6, "Jill"),
        (8, "Sally"),
    ];
    assert_eq!(result, expected.map(|(id, name)| (id, name.to_owned())));
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "recipes")]
struct Recipe {
    #[column(primary_key)]
    id: i32,
    #[column(name = "publishedAt")]
    published_at: Option<jiff::civil::DateTime>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "creators")]
struct Creator {
    #[column(primary_key)]
    id: i32,
    #[column(name = "publishedAt")]
    published_at: Option<jiff::civil::DateTime>,
}

// integration-tests/tests/pg/common-pt2.ts:251
#[tokio::test]
async fn set_operations_union_date_mode() {
    let db = connect(
        r#"create temporary table recipes (
            id serial primary key,
            "publishedAt" timestamp default now()
        );
        create temporary table creators (
            id serial primary key,
            "publishedAt" timestamp default now()
        );"#,
    )
    .await;
    let recipe = PartialRow::new(recipes);
    db.insert(recipes).values(&recipe).await.unwrap();
    let creator = PartialRow::new(creators);
    db.insert(creators).values(&creator).await.unwrap();

    let recipes_query = db.select((recipes.id, recipes.published_at)).from(recipes);
    let creators_query = db
        .select((creators.id, creators.published_at))
        .from(creators);
    let result = creators_query.union(recipes_query).all().await.unwrap();

    assert!(!result.is_empty());
    for (_, published_at) in result {
        assert!(published_at.is_some());
    }
}

/// The ids the pagination tests insert.
const FIVE_IDS: [i32; 5] = [1, 2, 3, 4, 5];

/// Drizzle's table and rows of the aggregate tests.
fn create_aggregate_table(name: &str) -> String {
    format!(
        "create temporary table {name} (
            id serial not null,
            name text not null,
            value integer,
            null_only integer
        );
        insert into {name} (name, value) values
            ('value 1', 10), ('value 1', 20), ('value 2', 50), ('value 3', 20),
            ('value 4', 90), ('value 5', 10), ('value 6', null);"
    )
}

/// Drizzle reads sums and averages as strings, here a [`Numeric`] or an
/// `i64`.
#[expect(clippy::unwrap_used, reason = "test data fails the test loudly")]
fn numeric(value: &str) -> Numeric {
    value.parse().unwrap()
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "aggregate_table_3", ident = aggregate_table_3)]
struct Aggregate3 {
    id: i32,
    name: String,
    value: Option<i32>,
    null_only: Option<i32>,
}

// integration-tests/tests/pg/common-pt2.ts:291
#[tokio::test]
async fn aggregate_function_count() {
    let db = connect(&create_aggregate_table("aggregate_table_3")).await;

    let result = db
        .select((
            count(),
            count_non_null(aggregate_table_3.value),
            count_distinct(aggregate_table_3.name),
        ))
        .from(aggregate_table_3)
        .all()
        .await
        .unwrap();

    assert_eq!(result, [(7, 6, 6)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "aggregate_table_4", ident = aggregate_table_4)]
struct Aggregate4 {
    id: i32,
    name: String,
    value: Option<i32>,
    null_only: Option<i32>,
}

// integration-tests/tests/pg/common-pt2.ts:324
#[tokio::test]
async fn aggregate_function_avg() {
    let db = connect(&create_aggregate_table("aggregate_table_4")).await;

    let result = db
        .select((
            avg(aggregate_table_4.value),
            avg(aggregate_table_4.null_only),
            avg_distinct(aggregate_table_4.value),
        ))
        .from(aggregate_table_4)
        .all()
        .await
        .unwrap();

    assert_eq!(
        result,
        [(
            Some(numeric("33.3333333333333333")),
            None,
            Some(numeric("42.5000000000000000"))
        )]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "aggregate_table_5", ident = aggregate_table_5)]
struct Aggregate5 {
    id: i32,
    name: String,
    value: Option<i32>,
    null_only: Option<i32>,
}

// integration-tests/tests/pg/common-pt2.ts:359
#[tokio::test]
async fn aggregate_function_sum() {
    let db = connect(&create_aggregate_table("aggregate_table_5")).await;

    let result = db
        .select((
            sum(aggregate_table_5.value),
            sum(aggregate_table_5.null_only),
            sum_distinct(aggregate_table_5.value),
        ))
        .from(aggregate_table_5)
        .all()
        .await
        .unwrap();

    assert_eq!(result, [(Some(200), None, Some(170))]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "aggregate_table_6", ident = aggregate_table_6)]
struct Aggregate6 {
    id: i32,
    name: String,
    value: Option<i32>,
    null_only: Option<i32>,
}

// integration-tests/tests/pg/common-pt2.ts:394
#[tokio::test]
async fn aggregate_function_max() {
    let db = connect(&create_aggregate_table("aggregate_table_6")).await;

    let result = db
        .select((
            max(aggregate_table_6.value),
            max(aggregate_table_6.null_only),
        ))
        .from(aggregate_table_6)
        .all()
        .await
        .unwrap();

    assert_eq!(result, [(Some(90), None)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "aggregate_table_7", ident = aggregate_table_7)]
struct Aggregate7 {
    id: i32,
    name: String,
    value: Option<i32>,
    null_only: Option<i32>,
}

// integration-tests/tests/pg/common-pt2.ts:425
#[tokio::test]
async fn aggregate_function_min() {
    let db = connect(&create_aggregate_table("aggregate_table_7")).await;

    let result = db
        .select((
            min(aggregate_table_7.value),
            min(aggregate_table_7.null_only),
        ))
        .from(aggregate_table_7)
        .all()
        .await
        .unwrap();

    assert_eq!(result, [(Some(10), None)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "arrays_tests_7", ident = arrays_tests_7)]
struct ArraysTests7 {
    #[column(primary_key)]
    id: i32,
    tags: Option<Vec<String>>,
    nested: Option<Vec<Vec<String>>>,
    numbers: Vec<i32>,
}

// integration-tests/tests/pg/common-pt2.ts:456
#[tokio::test]
async fn array_mapping_and_parsing() {
    let db = connect(
        "create temporary table arrays_tests_7 (
            id serial primary key,
            tags text[],
            nested text[][],
            numbers integer[] not null
        );",
    )
    .await;
    let strings = |values: [&str; 2]| values.map(str::to_owned).to_vec();
    let tags = vec![String::new(), "b".to_owned(), "c".to_owned()];
    let nested = vec![strings(["1", ""]), strings(["3", "\\a"])];

    let row = PartialRow::new(arrays_tests_7)
        .set(arrays_tests_7.tags, Some(tags.clone()))
        .set(arrays_tests_7.nested, Some(nested.clone()))
        .set(arrays_tests_7.numbers, vec![1, 2, 3]);
    db.insert(arrays_tests_7).values(&row).await.unwrap();

    let result = db.select(()).from(arrays_tests_7).all().await.unwrap();
    assert_eq!(
        result,
        [ArraysTests7 {
            id: 1,
            tags: Some(tags),
            nested: Some(nested),
            numbers: vec![1, 2, 3],
        }]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema", name = "users", ident = my_schema_users)]
struct MySchemaUser {
    #[column(primary_key)]
    id: i32,
    name: String,
    verified: bool,
    jsonb: Option<serde_json::Value>,
    created_at: Timestamp,
}

// integration-tests/tests/pg/common-pt2.ts:872
#[tokio::test]
async fn my_schema_select_all_fields() {
    let db = connect(&create_my_schema_users_with_created_at("users")).await;

    let now = Timestamp::now();
    db.insert(my_schema_users)
        .values(&PartialRow::new(my_schema_users).set(my_schema_users.name, "John"))
        .await
        .unwrap();
    let result = db.select(()).from(my_schema_users).all().await.unwrap();

    assert_recent_time(result[0].created_at, now, 300);
    assert_eq!(
        result,
        [MySchemaUser {
            id: 1,
            name: "John".to_owned(),
            verified: false,
            jsonb: None,
            created_at: result[0].created_at,
        }]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema", name = "users_10", ident = my_schema_users_10)]
struct MySchemaUser10 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:904
#[tokio::test]
async fn my_schema_select_sql() {
    // Never committed, as in `my_schema_update_with_returning_partial`.
    let db = connect(
        r#"begin;
        create schema "mySchema";
        create table "mySchema".users_10 (id serial primary key, name text not null);"#,
    )
    .await;

    db.insert(my_schema_users_10)
        .values(&PartialRow::new(my_schema_users_10).set(my_schema_users_10.name, "John"))
        .await
        .unwrap();
    // Drizzle's untyped `sql` reads as `unknown`. Here a list needs the type.
    let users_result = db
        .select((sql!(String, "upper({})", my_schema_users_10.name),))
        .from(my_schema_users_10)
        .all()
        .await
        .unwrap();

    assert_eq!(users_result, [("JOHN".to_owned(),)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema", name = "users_111", ident = my_schema_users_111)]
struct MySchemaUser111 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:923
#[tokio::test]
async fn my_schema_select_typed_sql() {
    // Never committed, as in `my_schema_update_with_returning_partial`.
    let db = connect(
        r#"begin;
        create schema "mySchema";
        create table "mySchema".users_111 (id serial primary key, name text not null);"#,
    )
    .await;

    db.insert(my_schema_users_111)
        .values(&PartialRow::new(my_schema_users_111).set(my_schema_users_111.name, "John"))
        .await
        .unwrap();
    let users_result = db
        .select((sql!(String, "upper({})", my_schema_users_111.name),))
        .from(my_schema_users_111)
        .all()
        .await
        .unwrap();

    assert_eq!(users_result, [("JOHN".to_owned(),)]);
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "users_distinct_1", ident = users_distinct_1)]
struct UserDistinct1 {
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:942
#[tokio::test]
async fn my_schema_select_distinct() {
    // Drizzle's test uses a table without a schema too.
    let db = connect(
        "create temporary table users_distinct_1 (id integer not null, name text not null);",
    )
    .await;
    let user = |id, name: &str| UserDistinct1 {
        id,
        name: name.to_owned(),
    };

    db.insert(users_distinct_1)
        .values(&[
            user(1, "John"),
            user(1, "John"),
            user(2, "John"),
            user(1, "Jane"),
        ])
        .await
        .unwrap();
    let users1 = db
        .select_distinct(())
        .from(users_distinct_1)
        .order_by((users_distinct_1.id, users_distinct_1.name))
        .all()
        .await
        .unwrap();
    let users2 = db
        .select(())
        .from(users_distinct_1)
        .distinct_on(users_distinct_1.id)
        .order_by(users_distinct_1.id)
        .all()
        .await
        .unwrap();
    let users3 = db
        .select((users_distinct_1.name,))
        .from(users_distinct_1)
        .distinct_on(users_distinct_1.name)
        .order_by(users_distinct_1.name)
        .all()
        .await
        .unwrap();

    assert_eq!(users1, [user(1, "Jane"), user(1, "John"), user(2, "John")]);

    let ids: Vec<i32> = users2.iter().map(|user| user.id).collect();
    assert_eq!(ids, [1, 2]);

    assert_eq!(users3, [("Jane".to_owned(),), ("John".to_owned(),)]);
}

// integration-tests/tests/pg/common-pt2.ts:986
#[tokio::test]
async fn my_schema_insert_returning_sql() {
    // Never committed, as in `my_schema_update_with_returning_partial`.
    let db = connect(
        r#"begin;
        create schema "mySchema";
        create table "mySchema".users_2 (id serial primary key, name text not null);"#,
    )
    .await;

    let result = db
        .insert(my_schema_users_2)
        .values(&PartialRow::new(my_schema_users_2).set(my_schema_users_2.name, "John"))
        .returning_columns((sql!(String, "upper({})", my_schema_users_2.name),))
        .await
        .unwrap();

    assert_eq!(result, [("JOHN".to_owned(),)]);
}

// integration-tests/tests/pg/common-pt2.ts:1008
#[tokio::test]
async fn my_schema_delete_returning_sql() {
    // Never committed, as in `my_schema_update_with_returning_partial`.
    let db = connect(
        r#"begin;
        create schema "mySchema";
        create table "mySchema".users_3 (id serial primary key, name text not null);"#,
    )
    .await;

    db.insert(my_schema_users_3)
        .values(&PartialRow::new(my_schema_users_3).set(my_schema_users_3.name, "John"))
        .await
        .unwrap();
    let result = db
        .delete(my_schema_users_3)
        .where_(eq(my_schema_users_3.name, "John"))
        .returning_columns((sql!(String, "upper({})", my_schema_users_3.name),))
        .await
        .unwrap();

    assert_eq!(result, [("JOHN".to_owned(),)]);
}

// integration-tests/tests/pg/common-pt2.ts:1031
#[tokio::test]
async fn my_schema_update_with_returning_partial() {
    // The schema is created in a transaction that is never committed, so it
    // vanishes with the connection. A parallel test creating the same schema
    // waits for this one to end (decision #43).
    let db = connect(
        r#"begin;
        create schema "mySchema";
        create table "mySchema".users_4 (id serial primary key, name text not null);"#,
    )
    .await;

    let john = PartialRow::new(my_schema_users_4).set(my_schema_users_4.name, "John");
    db.insert(my_schema_users_4).values(&john).await.unwrap();
    let result = db
        .update(my_schema_users_4)
        .set(my_schema_users_4.name, "Jane")
        .where_(eq(my_schema_users_4.name, "John"))
        .returning_columns((my_schema_users_4.id, my_schema_users_4.name))
        .await
        .unwrap();

    assert_eq!(result, [(1, "Jane".to_owned())]);
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema", name = "users_5", ident = my_schema_users_5)]
struct MySchemaUser5 {
    #[column(primary_key)]
    id: i32,
    name: String,
    verified: bool,
    jsonb: Option<serde_json::Value>,
    created_at: Timestamp,
}

// integration-tests/tests/pg/common-pt2.ts:1056
#[tokio::test]
async fn my_schema_delete_with_returning_all_fields() {
    let db = connect(&create_my_schema_users_with_created_at("users_5")).await;

    let before = Timestamp::now();
    db.insert(my_schema_users_5)
        .values(&PartialRow::new(my_schema_users_5).set(my_schema_users_5.name, "John"))
        .await
        .unwrap();
    let result = db
        .delete(my_schema_users_5)
        .where_(eq(my_schema_users_5.name, "John"))
        .returning()
        .await
        .unwrap();

    assert_recent_time(result[0].created_at, before, 300);
    assert_eq!(
        result,
        [MySchemaUser5 {
            id: 1,
            name: "John".to_owned(),
            verified: false,
            jsonb: None,
            created_at: result[0].created_at,
        }]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema", name = "users_6", ident = my_schema_users_6)]
struct MySchemaUser6 {
    #[column(primary_key)]
    id: i32,
    name: String,
    verified: bool,
    jsonb: Option<serde_json::Value>,
    created_at: Timestamp,
}

// integration-tests/tests/pg/common-pt2.ts:1097
#[tokio::test]
async fn my_schema_insert_select() {
    let db = connect(&create_my_schema_users_with_created_at("users_6")).await;
    let user = |id, name: &str, created_at| MySchemaUser6 {
        id,
        name: name.to_owned(),
        verified: false,
        jsonb: None,
        created_at,
    };

    db.insert(my_schema_users_6)
        .values(&PartialRow::new(my_schema_users_6).set(my_schema_users_6.name, "John"))
        .await
        .unwrap();
    let result = db.select(()).from(my_schema_users_6).all().await.unwrap();
    assert_eq!(result, [user(1, "John", result[0].created_at)]);

    db.insert(my_schema_users_6)
        .values(&PartialRow::new(my_schema_users_6).set(my_schema_users_6.name, "Jane"))
        .await
        .unwrap();
    let result2 = db.select(()).from(my_schema_users_6).all().await.unwrap();
    assert_eq!(
        result2,
        [
            user(1, "John", result2[0].created_at),
            user(2, "Jane", result2[1].created_at),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema", name = "users_7", ident = my_schema_users_7)]
struct MySchemaUser7 {
    #[column(primary_key)]
    id: i32,
    name: String,
    verified: bool,
    jsonb: Option<serde_json::Value>,
    created_at: Timestamp,
}

// integration-tests/tests/pg/common-pt2.ts:1143
#[tokio::test]
async fn my_schema_insert_with_overridden_default_values() {
    let db = connect(&create_my_schema_users_with_created_at("users_7")).await;

    let john = PartialRow::new(my_schema_users_7)
        .set(my_schema_users_7.name, "John")
        .set(my_schema_users_7.verified, true);
    db.insert(my_schema_users_7).values(&john).await.unwrap();
    let result = db.select(()).from(my_schema_users_7).all().await.unwrap();

    assert_eq!(
        result,
        [MySchemaUser7 {
            id: 1,
            name: "John".to_owned(),
            verified: true,
            jsonb: None,
            created_at: result[0].created_at,
        }]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema", name = "users_8", ident = my_schema_users_8)]
struct MySchemaUser8 {
    #[column(primary_key)]
    id: i32,
    name: String,
    verified: bool,
    jsonb: Option<serde_json::Value>,
    created_at: Timestamp,
}

// integration-tests/tests/pg/common-pt2.ts:1174
#[tokio::test]
async fn my_schema_insert_many() {
    let db = connect(&create_my_schema_users_with_created_at("users_8")).await;
    let table = my_schema_users_8;

    db.insert(table)
        .values(&[
            PartialRow::new(table).set(table.name, "John"),
            PartialRow::new(table)
                .set(table.name, "Bruce")
                .set(table.jsonb, Some(json!(["foo", "bar"]))),
            PartialRow::new(table).set(table.name, "Jane"),
            PartialRow::new(table)
                .set(table.name, "Austin")
                .set(table.verified, true),
        ])
        .await
        .unwrap();
    let result = db
        .select((table.id, table.name, table.jsonb, table.verified))
        .from(table)
        .all()
        .await
        .unwrap();

    let user = |id, name: &str, jsonb, verified| (id, name.to_owned(), jsonb, verified);
    assert_eq!(
        result,
        [
            user(1, "John", None, false),
            user(2, "Bruce", Some(json!(["foo", "bar"])), false),
            user(3, "Jane", None, false),
            user(4, "Austin", None, true),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema", name = "users_104", ident = my_schema_users_104)]
struct MySchemaUser104 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

/// Drizzle's `alias(.., 'customer')`.
struct Customer;

impl Alias for Customer {
    const NAME: &'static str = "customer";
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema", name = "users_9", ident = my_schema_users_9)]
struct MySchemaUser9 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:1213
#[tokio::test]
async fn my_schema_select_with_group_by_as_field() {
    // Never committed, as in `my_schema_update_with_returning_partial`.
    let db = connect(
        r#"begin;
        create schema "mySchema";
        create table "mySchema".users_9 (id serial primary key, name text not null);
        insert into "mySchema".users_9 (name) values ('John'), ('Jane'), ('Jane');"#,
    )
    .await;

    let result = db
        .select((my_schema_users_9.name,))
        .from(my_schema_users_9)
        .group_by(my_schema_users_9.name)
        .all()
        .await
        .unwrap();

    assert_eq!(result, [("Jane".to_owned(),), ("John".to_owned(),)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema", name = "users_101", ident = my_schema_users_101)]
struct MySchemaUser101 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:1237
#[tokio::test]
async fn my_schema_select_with_group_by_as_column_sql() {
    // Never committed, as in `my_schema_update_with_returning_partial`.
    let db = connect(
        r#"begin;
        create schema "mySchema";
        create table "mySchema".users_101 (id serial primary key, name text not null);
        insert into "mySchema".users_101 (name) values ('John'), ('Jane'), ('Jane');"#,
    )
    .await;

    let result = db
        .select((my_schema_users_101.name,))
        .from(my_schema_users_101)
        .group_by((
            my_schema_users_101.id,
            sql!(String, "{}", my_schema_users_101.name),
        ))
        .order_by(my_schema_users_101.name)
        .all()
        .await
        .unwrap();

    assert_eq!(
        result,
        [
            ("Jane".to_owned(),),
            ("Jane".to_owned(),),
            ("John".to_owned(),)
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema_11", name = "users", ident = my_schema_11_users)]
struct MySchema11User {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:1266
#[tokio::test]
async fn my_schema_build_query() {
    let db = connect("").await;

    let query = db
        .select((my_schema_11_users.id, my_schema_11_users.name))
        .from(my_schema_11_users)
        .group_by((my_schema_11_users.id, my_schema_11_users.name))
        .to_sql();

    assert_eq!(
        query,
        (
            r#"select "id", "name" from "mySchema_11"."users" group by "mySchema_11"."users"."id", "mySchema_11"."users"."name""#
                .to_owned(),
            vec![]
        )
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema", name = "users_105", ident = my_schema_users_105)]
struct MySchemaUser105 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:1286
#[tokio::test]
async fn my_schema_partial_join_with_alias() {
    // Never committed, as in `my_schema_update_with_returning_partial`.
    let db = connect(
        r#"begin;
        create schema "mySchema";
        create table "mySchema".users_105 (id serial primary key, name text not null);
        insert into "mySchema".users_105 values (10, 'Ivan'), (11, 'Hans');"#,
    )
    .await;
    let customer = my_schema_users_105.alias::<Customer>();

    let result = db
        .select((
            (my_schema_users_105.id, my_schema_users_105.name),
            (customer.id, customer.name),
        ))
        .from(my_schema_users_105)
        .left_join(customer, eq(customer.id, 11))
        .where_(eq(my_schema_users_105.id, 10))
        .all()
        .await
        .unwrap();

    assert_eq!(
        result,
        [((10, "Ivan".to_owned()), Some((11, "Hans".to_owned())))]
    );
}

// integration-tests/tests/pg/common-pt2.ts:1327
#[tokio::test]
async fn my_schema_insert_with_spaces() {
    // Never committed, as in `my_schema_update_with_returning_partial`.
    let db = connect(
        r#"begin;
        create schema "mySchema";
        create table "mySchema".users_104 (id serial primary key, name text not null);"#,
    )
    .await;

    db.insert(my_schema_users_104)
        .values(
            &PartialRow::new(my_schema_users_104)
                .set(my_schema_users_104.name, sql!("'Jo   h     n'")),
        )
        .await
        .unwrap();
    let result = db.select(()).from(my_schema_users_104).all().await.unwrap();

    assert_eq!(
        result,
        [MySchemaUser104 {
            id: 1,
            name: "Jo   h     n".to_owned(),
        }]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema", name = "users_103", ident = my_schema_users_103)]
struct MySchemaUser103 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Placeholders)]
struct UserIdAndLimit {
    id: i32,
    limit: i64,
}

// integration-tests/tests/pg/common-pt2.ts:1344
#[tokio::test]
async fn my_schema_prepared_statement_with_placeholder_in_limit() {
    let db = connect(
        r#"begin;
        create schema "mySchema";
        create table "mySchema".users_103 (id serial primary key, name text not null);"#,
    )
    .await;
    let users = my_schema_users_103;

    db.insert(users)
        .values(&PartialRow::new(users).set(users.name, "John"))
        .await
        .unwrap();
    let input = UserIdAndLimit::placeholders();
    let stmt = db
        .select((users.id, users.name))
        .from(users)
        .where_(eq(users.id, input.id))
        .limit(input.limit)
        .prepare();
    let values = UserIdAndLimit { id: 1, limit: 1 };
    let result = stmt.execute(&db, values).await.unwrap();

    assert_eq!(result, [(1, "John".to_owned())]);
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema_15", name = "users", ident = my_schema_15_users)]
struct MySchema15User {
    #[column(primary_key)]
    id: i32,
    name: String,
    verified: bool,
    jsonb: Option<serde_json::Value>,
    created_at: Timestamp,
}

// integration-tests/tests/pg/common-pt2.ts:1373
#[tokio::test]
async fn my_schema_build_query_insert_with_on_conflict_do_update_multiple_columns() {
    let db = connect("").await;
    let table = my_schema_15_users;

    let query = db
        .insert(table)
        .values(
            &PartialRow::new(table)
                .set(table.name, "John")
                .set(table.jsonb, Some(json!(["foo", "bar"]))),
        )
        .on_conflict_do_update(DoUpdate::target((table.id, table.name)).set(table.name, "John1"))
        .to_sql();

    assert_eq!(
        query,
        (
            r#"insert into "mySchema_15"."users" ("id", "name", "verified", "jsonb", "created_at") values (default, $1, default, $2, default) on conflict ("id","name") do update set "name" = $3"#
                .to_owned(),
            vec![
                Value::Text("John".to_owned()),
                Value::Json(r#"["foo","bar"]"#.to_owned()),
                Value::Text("John1".to_owned()),
            ]
        )
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema_16", name = "users", ident = my_schema_16_users)]
struct MySchema16User {
    #[column(primary_key)]
    id: i32,
    name: String,
    verified: bool,
    jsonb: Option<serde_json::Value>,
    created_at: Timestamp,
}

// integration-tests/tests/pg/common-pt2.ts:1413
#[tokio::test]
async fn my_schema_build_query_insert_with_on_conflict_do_nothing_and_target() {
    let db = connect("").await;
    let table = my_schema_16_users;

    let query = db
        .insert(table)
        .values(
            &PartialRow::new(table)
                .set(table.name, "John")
                .set(table.jsonb, Some(json!(["foo", "bar"]))),
        )
        .on_conflict_do_nothing(DoNothing::target(table.id))
        .to_sql();

    assert_eq!(
        query,
        (
            r#"insert into "mySchema_16"."users" ("id", "name", "verified", "jsonb", "created_at") values (default, $1, default, $2, default) on conflict ("id") do nothing"#
                .to_owned(),
            vec![
                Value::Text("John".to_owned()),
                Value::Json(r#"["foo","bar"]"#.to_owned()),
            ]
        )
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema", name = "users_99", ident = my_schema_users_99)]
struct MySchemaUser99 {
    #[column(primary_key)]
    id: i32,
    name: String,
    verified: bool,
    jsonb: Option<serde_json::Value>,
    created_at: Timestamp,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_17", ident = users_17)]
struct User17 {
    #[column(primary_key)]
    id: i32,
    name: String,
    verified: bool,
    jsonb: Option<serde_json::Value>,
    created_at: Timestamp,
}

// integration-tests/tests/pg/common-pt2.ts:1449
#[tokio::test]
async fn my_schema_select_from_tables_with_same_name_from_different_schema_using_alias() {
    let db = connect(&format!(
        "{}
        create temporary table users_17 (
            id serial primary key,
            name text not null,
            verified boolean not null default false,
            jsonb jsonb,
            created_at timestamptz not null default now()
        );",
        create_my_schema_users_with_created_at("users_99")
    ))
    .await;

    db.insert(my_schema_users_99)
        .values(
            &PartialRow::new(my_schema_users_99)
                .set(my_schema_users_99.id, 10)
                .set(my_schema_users_99.name, "Ivan"),
        )
        .await
        .unwrap();
    db.insert(users_17)
        .values(
            &PartialRow::new(users_17)
                .set(users_17.id, 11)
                .set(users_17.name, "Hans"),
        )
        .await
        .unwrap();
    let customer_alias = users_17.alias::<Customer>();
    let result = db
        .select(())
        .from(my_schema_users_99)
        .left_join(customer_alias, eq(customer_alias.id, 11))
        .where_(eq(customer_alias.id, 11))
        .all()
        .await
        .unwrap();

    let [(user, Some(customer))] = result.as_slice() else {
        panic!("expected one row with a customer, got {result:?}");
    };
    assert_eq!(
        *user,
        MySchemaUser99 {
            id: 10,
            name: "Ivan".to_owned(),
            verified: false,
            jsonb: None,
            created_at: user.created_at,
        }
    );
    assert_eq!(
        *customer,
        User17 {
            id: 11,
            name: "Hans".to_owned(),
            verified: false,
            jsonb: None,
            created_at: customer.created_at,
        }
    );
}

// integration-tests/tests/pg/common-pt2.ts:1678
#[tokio::test]
async fn limit_0() {
    let db =
        connect("create temporary table users_120 (id serial primary key, name text not null);")
            .await;
    let john = PartialRow::new(users_120).set(users_120.name, "John");
    db.insert(users_120).values(&john).await.unwrap();

    let result = db.select(()).from(users_120).limit(0).all().await.unwrap();

    assert_eq!(result, []);
}

// integration-tests/tests/pg/common-pt2.ts:1692
#[tokio::test]
async fn limit_minus_1() {
    let db =
        connect("create temporary table users_21 (id serial primary key, name text not null);")
            .await;

    // A negative limit isn't dropped: it reaches the database, which rejects it.
    let query = db.select(()).from(users_21).limit(-1);
    assert_eq!(query.to_sql().1, [Value::I64(-1)]);
    assert!(query.all().await.is_err());
}

// integration-tests/tests/pg/common-pt2.ts:1706
#[tokio::test]
async fn pagination_limit() {
    let db = connect("create temporary table pagination_1 (id integer primary key);").await;
    let rows = FIVE_IDS.map(|id| Pagination1 { id });
    db.insert(pagination_1).values(&rows).await.unwrap();
    let query = || db.select(()).from(pagination_1).order_by(pagination_1.id);
    let ids = |rows: Vec<Pagination1>| rows.into_iter().map(|row| row.id).collect::<Vec<_>>();

    assert_eq!(
        query().limit(0).to_sql(),
        (
            r#"select "id" from "pagination_1" order by "pagination_1"."id" limit $1"#.to_owned(),
            vec![Value::I64(0)]
        )
    );
    assert_eq!(ids(query().limit(0).all().await.unwrap()), [0; 0]);
    assert_eq!(ids(query().limit(2).all().await.unwrap()), [1, 2]);
    assert_eq!(ids(query().limit(5).all().await.unwrap()), [1, 2, 3, 4, 5]);
    assert_eq!(ids(query().limit(10).all().await.unwrap()), [1, 2, 3, 4, 5]);
}

// integration-tests/tests/pg/common-pt2.ts:1725
#[tokio::test]
async fn pagination_offset() {
    let db = connect("create temporary table pagination_2 (id integer primary key);").await;
    let rows = FIVE_IDS.map(|id| Pagination2 { id });
    db.insert(pagination_2).values(&rows).await.unwrap();
    let query = || db.select(()).from(pagination_2).order_by(pagination_2.id);
    let ids = |rows: Vec<Pagination2>| rows.into_iter().map(|row| row.id).collect::<Vec<_>>();

    assert_eq!(
        query().offset(0).to_sql(),
        (
            r#"select "id" from "pagination_2" order by "pagination_2"."id" offset $1"#.to_owned(),
            vec![Value::I64(0)]
        )
    );
    assert_eq!(ids(query().offset(0).all().await.unwrap()), [1, 2, 3, 4, 5]);
    assert_eq!(ids(query().offset(2).all().await.unwrap()), [3, 4, 5]);
    assert_eq!(ids(query().offset(5).all().await.unwrap()), [0; 0]);
    assert_eq!(ids(query().offset(10).all().await.unwrap()), [0; 0]);
}

// integration-tests/tests/pg/common-pt2.ts:1743
#[tokio::test]
async fn pagination_limit_with_offset() {
    let db = connect("create temporary table pagination_3 (id integer primary key);").await;
    let rows = FIVE_IDS.map(|id| Pagination3 { id });
    db.insert(pagination_3).values(&rows).await.unwrap();
    let query = || db.select(()).from(pagination_3).order_by(pagination_3.id);
    let ids = |rows: Vec<Pagination3>| rows.into_iter().map(|row| row.id).collect::<Vec<_>>();

    assert_eq!(
        query().limit(0).offset(0).to_sql(),
        (
            r#"select "id" from "pagination_3" order by "pagination_3"."id" limit $1 offset $2"#
                .to_owned(),
            vec![Value::I64(0), Value::I64(0)]
        )
    );
    assert_eq!(ids(query().limit(0).offset(0).all().await.unwrap()), [0; 0]);
    assert_eq!(ids(query().limit(0).offset(2).all().await.unwrap()), [0; 0]);
    assert_eq!(ids(query().limit(2).offset(0).all().await.unwrap()), [1, 2]);
    assert_eq!(ids(query().limit(2).offset(2).all().await.unwrap()), [3, 4]);
    assert_eq!(ids(query().limit(2).offset(4).all().await.unwrap()), [5]);
    assert_eq!(ids(query().limit(2).offset(5).all().await.unwrap()), [0; 0]);
    assert_eq!(
        ids(query().limit(10).offset(3).all().await.unwrap()),
        [4, 5]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "pagination_4", ident = pagination_4)]
struct Pagination4 {
    #[column(primary_key)]
    id: i32,
}

#[derive(Placeholders)]
struct OnlyLimit {
    limit: i64,
}

#[derive(Placeholders)]
struct OnlyOffset {
    offset: i64,
}

#[derive(Placeholders)]
struct LimitOffset {
    limit: i64,
    offset: i64,
}

// integration-tests/tests/pg/common-pt2.ts:1764
#[tokio::test]
async fn pagination_placeholders() {
    let db = connect("create temporary table pagination_4 (id integer primary key);").await;
    let items = pagination_4;
    let rows = FIVE_IDS.map(|id| Pagination4 { id });
    db.insert(items).values(&rows).await.unwrap();
    let query = || db.select((items.id,)).from(items).order_by(items.id);

    let limit_stmt = query().limit(OnlyLimit::placeholders().limit).prepare();
    let limited = async |limit| limit_stmt.execute(&db, OnlyLimit { limit }).await.unwrap();
    assert_eq!(limited(0).await, []);
    assert_eq!(limited(2).await, [(1,), (2,)]);

    let offset_stmt = query().offset(OnlyOffset::placeholders().offset).prepare();
    let skipped = async |offset| {
        offset_stmt
            .execute(&db, OnlyOffset { offset })
            .await
            .unwrap()
    };
    assert_eq!(skipped(0).await, FIVE_IDS.map(|id| (id,)));
    assert_eq!(skipped(3).await, [(4,), (5,)]);

    let input = LimitOffset::placeholders();
    let stmt = query().limit(input.limit).offset(input.offset).prepare();
    let page = async |limit, offset| {
        let values = LimitOffset { limit, offset };
        stmt.execute(&db, values).await.unwrap()
    };
    assert_eq!(page(0, 0).await, []);
    assert_eq!(page(0, 2).await, []);
    assert_eq!(page(2, 0).await, [(1,), (2,)]);
    assert_eq!(page(2, 2).await, [(3,), (4,)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "pagination_5", ident = pagination_5)]
struct Pagination5 {
    #[column(primary_key)]
    id: i32,
}

// integration-tests/tests/pg/common-pt2.ts:1794
#[tokio::test]
async fn pagination_set_operations() {
    let db = connect("create temporary table pagination_5 (id integer primary key);").await;
    let items = pagination_5;
    let rows = FIVE_IDS.map(|id| Pagination5 { id });
    db.insert(items).values(&rows).await.unwrap();
    let item_ids = || db.select((items.id,)).from(items);
    let query = || {
        item_ids()
            .where_(lt(items.id, 4))
            .union(item_ids().where_(gte(items.id, 3)))
            .order_by(items.id)
    };

    assert_eq!(
        query().offset(0).to_sql(),
        (
            r#"(select "id" from "pagination_5" where "pagination_5"."id" < $1) union (select "id" from "pagination_5" where "pagination_5"."id" >= $2) order by "id" offset $3"#
                .to_owned(),
            vec![Value::I32(4), Value::I32(3), Value::I64(0)]
        )
    );
    assert_eq!(query().limit(0).all().await.unwrap(), []);
    assert_eq!(query().limit(2).all().await.unwrap(), [(1,), (2,)]);
    assert_eq!(
        query().offset(0).all().await.unwrap(),
        FIVE_IDS.map(|id| (id,))
    );
    assert_eq!(query().offset(3).all().await.unwrap(), [(4,), (5,)]);
    assert_eq!(query().limit(0).offset(0).all().await.unwrap(), []);
    assert_eq!(
        query().limit(2).offset(0).all().await.unwrap(),
        [(1,), (2,)]
    );
    assert_eq!(
        query().limit(2).offset(2).all().await.unwrap(),
        [(3,), (4,)]
    );

    let input = LimitOffset::placeholders();
    let stmt = query().limit(input.limit).offset(input.offset).prepare();
    let page = async |limit, offset| {
        let values = LimitOffset { limit, offset };
        stmt.execute(&db, values).await.unwrap()
    };
    assert_eq!(page(0, 0).await, []);
    assert_eq!(page(2, 0).await, [(1,), (2,)]);
    assert_eq!(page(2, 3).await, [(4,), (5,)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "pagination_6", ident = pagination_6)]
struct Pagination6 {
    #[column(primary_key)]
    id: i32,
    kind: String,
}

#[expect(dead_code, reason = "the test reads its column, not its rows")]
#[derive(Table)]
#[table(subquery, name = "candidates")]
struct Candidate {
    id: i32,
}

// integration-tests/tests/pg/common-pt2.ts:1826
#[tokio::test]
async fn pagination_subquery_fenced_with_offset_0() {
    let db = connect(
        "create temporary table pagination_6 (id integer primary key, kind text not null);",
    )
    .await;
    let items = pagination_6;
    let rows = [(1, "email"), (2, "sms"), (3, "email")].map(|(id, kind)| Pagination6 {
        id,
        kind: kind.to_owned(),
    });
    db.insert(items).values(&rows).await.unwrap();

    let fenced = db
        .select((items.id,))
        .from(items)
        .where_(eq(items.kind, "email"))
        .offset(0);
    let query = db
        .select((items.id,))
        .from(items)
        .inner_join(fenced.as_(candidates), eq(candidates.id, items.id))
        .order_by(items.id);

    assert_eq!(
        query.to_sql(),
        (
            r#"select "pagination_6"."id" from "pagination_6" inner join (select "pagination_6"."id" from "pagination_6" where "pagination_6"."kind" = $1 offset $2) "candidates" on "candidates"."id" = "pagination_6"."id" order by "pagination_6"."id""#
                .to_owned(),
            vec![Value::Text("email".to_owned()), Value::I64(0)]
        )
    );
    assert_eq!(query.all().await.unwrap(), [(1,), (3,)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_22", ident = users_22)]
struct User22 {
    #[column(primary_key)]
    id: i64,
    first_name: Option<String>,
    last_name: Option<String>,
    admin: Option<bool>,
}

// integration-tests/tests/pg/common-pt2.ts:1850
// The names of the fields are the names of the columns.
#[tokio::test]
async fn object_keys_as_column_names() {
    let db = connect(
        "create temporary table users_22 (
            id bigserial primary key,
            first_name varchar,
            last_name varchar(50),
            admin boolean
        );",
    )
    .await;
    let user = |first_name: &str, last_name: &str, admin| {
        PartialRow::new(users_22)
            .set(users_22.first_name, Some(first_name.to_owned()))
            .set(users_22.last_name, Some(last_name.to_owned()))
            .set(users_22.admin, Some(admin))
    };
    db.insert(users_22)
        .values(&[user("John", "Doe", true), user("Jane", "Smith", false)])
        .await
        .unwrap();

    let result = db
        .select((users_22.id, users_22.first_name, users_22.last_name))
        .from(users_22)
        .where_(eq(users_22.admin, Some(true)))
        .all()
        .await
        .unwrap();

    assert_eq!(
        result,
        [(1, Some("John".to_owned()), Some("Doe".to_owned()))]
    );
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "json_table_23", ident = json_table_23)]
struct JsonTable23 {
    json: Option<serde_json::Value>,
    jsonb: Option<serde_json::Value>,
}

// integration-tests/tests/pg/common-pt2.ts:1881
#[tokio::test]
async fn proper_json_and_jsonb_handling() {
    let db = connect("create temporary table json_table_23 (json json, jsonb jsonb);").await;
    let row = JsonTable23 {
        json: Some(json!({ "name": "Tom", "age": 75 })),
        jsonb: Some(json!({ "name": "Pete", "age": 23 })),
    };

    db.insert(json_table_23).values(&row).await.unwrap();
    let result = db.select(()).from(json_table_23).all().await.unwrap();
    let just_names = db
        .select((
            sql!(String, "{}->>'name'", json_table_23.json).as_("name1"),
            sql!(String, "{}->>'name'", json_table_23.jsonb).as_("name2"),
        ))
        .from(json_table_23)
        .all()
        .await
        .unwrap();

    assert_eq!(result, [row]);
    assert_eq!(just_names, [("Tom".to_owned(), "Pete".to_owned())]);
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "json_table_sql_3", ident = json_table_sql_3)]
struct JsonTableSql3 {
    json: Option<serde_json::Value>,
    jsonb: Option<serde_json::Value>,
}

// integration-tests/tests/pg/common-pt2.ts:1919
#[tokio::test]
async fn proper_json_and_jsonb_handling_sql_operator() {
    let db = connect("create temporary table json_table_sql_3 (json json, jsonb jsonb);").await;

    db.execute(sql!(
        r#"insert into {} ("json", "jsonb") values ({}, {})"#,
        json_table_sql_3,
        json!({ "name": "Tom", "age": 75 }),
        json!({ "name": "Pete", "age": 23 })
    ))
    .await
    .unwrap();

    let result = db.select(()).from(json_table_sql_3).all().await.unwrap();
    let just_names = db
        .select((
            sql!(String, "{}->>'name'", json_table_sql_3.json).as_("name1"),
            sql!(String, "{}->>'name'", json_table_sql_3.jsonb).as_("name2"),
        ))
        .from(json_table_sql_3)
        .all()
        .await
        .unwrap();

    assert_eq!(
        result,
        [JsonTableSql3 {
            json: Some(json!({ "name": "Tom", "age": 75 })),
            jsonb: Some(json!({ "name": "Pete", "age": 23 })),
        }]
    );
    assert_eq!(just_names, [("Tom".to_owned(), "Pete".to_owned())]);
}

/// Creates one of Drizzle's `json_test_*` tables: a serial id and a
/// `json` and a `jsonb` column, both not null.
fn create_json_test(name: &str) -> String {
    format!(
        "create temporary table {name} (
            id serial primary key,
            json json not null,
            jsonb jsonb not null
        );"
    )
}

/// The object the `json_test_*` cases write: `{ string: 'test', number: 123 }`.
fn json_test_object() -> serde_json::Value {
    json!({ "string": "test", "number": 123 })
}

/// What `->>` reads from the object's two fields in each column, as text.
fn json_test_fields_as_text() -> (String, String, String, String) {
    let (string, number) = ("test".to_owned(), "123".to_owned());
    (string.clone(), number.clone(), string, number)
}

/// What `->` reads from the object's two fields in each column, as JSON.
fn json_test_fields_as_json() -> (
    serde_json::Value,
    serde_json::Value,
    serde_json::Value,
    serde_json::Value,
) {
    (json!("test"), json!(123), json!("test"), json!(123))
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "json_test_24", ident = json_test_24)]
struct JsonTest24 {
    #[column(primary_key)]
    id: i32,
    json: serde_json::Value,
    jsonb: serde_json::Value,
}

// integration-tests/tests/pg/common-pt2.ts:1959
#[tokio::test]
async fn set_json_jsonb_fields_with_objects_and_retrieve_with_the_double_arrow_operator() {
    let db = connect(&create_json_test("json_test_24")).await;
    let table = json_test_24;

    db.insert(table)
        .values(
            &PartialRow::new(table)
                .set(table.json, json_test_object())
                .set(table.jsonb, json_test_object()),
        )
        .await
        .unwrap();

    let result = db
        .select((
            sql!(String, "{}->>'string'", table.json),
            sql!(String, "{}->>'number'", table.json),
            sql!(String, "{}->>'string'", table.jsonb),
            sql!(String, "{}->>'number'", table.jsonb),
        ))
        .from(table)
        .all()
        .await
        .unwrap();

    assert_eq!(result, [json_test_fields_as_text()]);
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "json_test_25", ident = json_test_25)]
struct JsonTest25 {
    #[column(primary_key)]
    id: i32,
    json: serde_json::Value,
    jsonb: serde_json::Value,
}

// integration-tests/tests/pg/common-pt2.ts:1998
// Drizzle writes `sql`${JSON.stringify(obj)}``. A `String` never binds to a
// `json` parameter, so the SQL casts the text.
#[tokio::test]
async fn set_json_jsonb_fields_with_strings_and_retrieve_with_the_double_arrow_operator() {
    let db = connect(&create_json_test("json_test_25")).await;
    let table = json_test_25;
    let text = json_test_object().to_string();

    db.insert(table)
        .values(
            &PartialRow::new(table)
                .set(table.json, sql!("{}::text::json", text.clone()))
                .set(table.jsonb, sql!("{}::text::jsonb", text)),
        )
        .await
        .unwrap();

    let result = db
        .select((
            sql!(String, "{}->>'string'", table.json),
            sql!(String, "{}->>'number'", table.json),
            sql!(String, "{}->>'string'", table.jsonb),
            sql!(String, "{}->>'number'", table.jsonb),
        ))
        .from(table)
        .all()
        .await
        .unwrap();

    assert_eq!(result, [json_test_fields_as_text()]);
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "json_test_26", ident = json_test_26)]
struct JsonTest26 {
    #[column(primary_key)]
    id: i32,
    json: serde_json::Value,
    jsonb: serde_json::Value,
}

// integration-tests/tests/pg/common-pt2.ts:2037
#[tokio::test]
async fn set_json_jsonb_fields_with_objects_and_retrieve_with_the_arrow_operator() {
    let db = connect(&create_json_test("json_test_26")).await;
    let table = json_test_26;

    db.insert(table)
        .values(
            &PartialRow::new(table)
                .set(table.json, json_test_object())
                .set(table.jsonb, json_test_object()),
        )
        .await
        .unwrap();

    let result = db
        .select((
            sql!(serde_json::Value, "{}->'string'", table.json),
            sql!(serde_json::Value, "{}->'number'", table.json),
            sql!(serde_json::Value, "{}->'string'", table.jsonb),
            sql!(serde_json::Value, "{}->'number'", table.jsonb),
        ))
        .from(table)
        .all()
        .await
        .unwrap();

    assert_eq!(result, [json_test_fields_as_json()]);
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "json_test_27", ident = json_test_27)]
struct JsonTest27 {
    #[column(primary_key)]
    id: i32,
    json: serde_json::Value,
    jsonb: serde_json::Value,
}

// integration-tests/tests/pg/common-pt2.ts:2076
// Drizzle writes `sql`${JSON.stringify(obj)}``, cast as in `:1998`.
#[tokio::test]
async fn set_json_jsonb_fields_with_strings_and_retrieve_with_the_arrow_operator() {
    let db = connect(&create_json_test("json_test_27")).await;
    let table = json_test_27;
    let text = json_test_object().to_string();

    db.insert(table)
        .values(
            &PartialRow::new(table)
                .set(table.json, sql!("{}::text::json", text.clone()))
                .set(table.jsonb, sql!("{}::text::jsonb", text)),
        )
        .await
        .unwrap();

    let result = db
        .select((
            sql!(serde_json::Value, "{}->'string'", table.json),
            sql!(serde_json::Value, "{}->'number'", table.json),
            sql!(serde_json::Value, "{}->'string'", table.jsonb),
            sql!(serde_json::Value, "{}->'number'", table.jsonb),
        ))
        .from(table)
        .all()
        .await
        .unwrap();

    assert_eq!(result, [json_test_fields_as_json()]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "cities_28", ident = cities_28)]
struct City28 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_28", ident = users_28)]
struct User28 {
    #[column(primary_key)]
    id: i32,
    name: String,
    city_id: i32,
}

// integration-tests/tests/pg/common-pt2.ts:2115
#[tokio::test]
async fn update_from() {
    let db = connect(
        "create temporary table cities_28 (id serial primary key, name text not null);
        create temporary table users_28 (
            id serial primary key,
            name text not null,
            city_id integer not null
        );
        insert into cities_28 (name) values ('New York City'), ('Seattle');
        insert into users_28 (name, city_id) values ('John', 1), ('Jane', 2);",
    )
    .await;

    let result: Vec<(User28, City28)> = db
        .update(users_28)
        .from(cities_28)
        .set(users_28.city_id, cities_28.id)
        .where_(and([
            eq(cities_28.name, "Seattle"),
            eq(users_28.name, "John"),
        ]))
        .returning()
        .await
        .unwrap();

    assert_eq!(
        result,
        [(
            User28 {
                id: 1,
                name: "John".to_owned(),
                city_id: 2,
            },
            City28 {
                id: 2,
                name: "Seattle".to_owned(),
            },
        )]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "cities_29", ident = cities_29)]
struct City29 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_108", ident = users_108)]
struct User108 {
    #[column(primary_key)]
    id: i32,
    name: String,
    city_id: i32,
}

/// Drizzle's `alias(users2Table, 'u')`.
struct AliasU;

impl Alias for AliasU {
    const NAME: &'static str = "u";
}

/// Drizzle's `alias(cities2Table, 'c')`.
struct AliasC;

impl Alias for AliasC {
    const NAME: &'static str = "c";
}

// integration-tests/tests/pg/common-pt2.ts:2160
#[tokio::test]
async fn update_from_with_alias() {
    let db = connect(
        "create temporary table cities_29 (id serial primary key, name text not null);
        create temporary table users_108 (
            id serial primary key,
            name text not null,
            city_id integer not null
        );
        insert into cities_29 (name) values ('New York City'), ('Seattle');
        insert into users_108 (name, city_id) values ('John', 1), ('Jane', 2);",
    )
    .await;

    let users = users_108.alias::<AliasU>();
    let cities = cities_29.alias::<AliasC>();
    let result: Vec<(User108, City29)> = db
        .update(users)
        .from(cities)
        .set(users.city_id, cities.id)
        .where_(and([eq(cities.name, "Seattle"), eq(users.name, "John")]))
        .returning()
        .await
        .unwrap();

    assert_eq!(
        result,
        [(
            User108 {
                id: 1,
                name: "John".to_owned(),
                city_id: 2,
            },
            City29 {
                id: 2,
                name: "Seattle".to_owned(),
            },
        )]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "states_30", ident = states_30)]
struct State30 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "cities_30", ident = cities_30)]
struct City30 {
    #[column(primary_key)]
    id: i32,
    name: String,
    state_id: Option<i32>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_30", ident = users_30)]
struct User30 {
    #[column(primary_key)]
    id: i32,
    name: String,
    city_id: i32,
}

// integration-tests/tests/pg/common-pt2.ts:2205
#[tokio::test]
async fn update_from_with_join() {
    let db = connect(
        "create temporary table states_30 (id serial primary key, name text not null);
        create temporary table cities_30 (
            id serial primary key,
            name text not null,
            state_id integer references states_30 (id)
        );
        create temporary table users_30 (
            id serial primary key,
            name text not null,
            city_id integer not null references cities_30 (id)
        );
        insert into states_30 (name) values ('New York'), ('Washington');
        insert into cities_30 (name, state_id)
            values ('New York City', 1), ('Seattle', 2), ('London', null);
        insert into users_30 (name, city_id) values ('John', 1), ('Jane', 2), ('Jack', 3);",
    )
    .await;

    let move_user = |city: &'static str, user: &'static str| {
        db.update(users_30)
            .from(cities_30)
            .left_join(states_30, eq(cities_30.state_id, states_30.id))
            .set(users_30.city_id, cities_30.id)
            .where_(and([eq(cities_30.name, city), eq(users_30.name, user)]))
            .returning()
    };
    let result1: Vec<(User30, City30, Option<State30>)> =
        move_user("Seattle", "John").await.unwrap();
    let result2: Vec<(User30, City30, Option<State30>)> =
        move_user("London", "Jack").await.unwrap();

    assert_eq!(
        result1,
        [(
            User30 {
                id: 1,
                name: "John".to_owned(),
                city_id: 2,
            },
            City30 {
                id: 2,
                name: "Seattle".to_owned(),
                state_id: Some(2),
            },
            Some(State30 {
                id: 2,
                name: "Washington".to_owned(),
            }),
        )]
    );
    assert_eq!(
        result2,
        [(
            User30 {
                id: 3,
                name: "Jack".to_owned(),
                city_id: 3,
            },
            City30 {
                id: 3,
                name: "London".to_owned(),
                state_id: None,
            },
            None,
        )]
    );
}

/// Drizzle's table and rows of the `$count` tests.
fn create_count_test(name: &str) -> String {
    format!(
        "create temporary table {name} (id integer not null, name text not null);
        insert into {name} values (1, 'First'), (2, 'Second'), (3, 'Third'), (4, 'Fourth');"
    )
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "count_test_33", ident = count_test_33)]
struct CountTest33 {
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:2453
#[tokio::test]
async fn count_separate() {
    let db = connect(&create_count_test("count_test_33")).await;

    let count = db.count(count_test_33).await.unwrap();

    assert_eq!(count, 4);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "count_test_35", ident = count_test_35)]
struct CountTest35 {
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:2502
#[tokio::test]
async fn count_separate_reuse() {
    let db = connect(&create_count_test("count_test_35")).await;
    let row = |id: i32, name: &str| CountTest35 {
        id,
        name: name.to_owned(),
    };

    let count = db.count(count_test_35);
    let count1 = count.clone().await.unwrap();
    db.insert(count_test_35)
        .values(&row(5, "fifth"))
        .await
        .unwrap();
    let count2 = count.clone().await.unwrap();
    db.insert(count_test_35)
        .values(&row(6, "sixth"))
        .await
        .unwrap();
    let count3 = count.await.unwrap();

    assert_eq!((count1, count2, count3), (4, 5, 6));
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "count_test_37", ident = count_test_37)]
struct CountTest37 {
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:2588
#[tokio::test]
async fn count_separate_with_filters() {
    let db = connect(&create_count_test("count_test_37")).await;

    let count = db
        .count(count_test_37)
        .where_(gt(count_test_37.id, 1))
        .await
        .unwrap();

    assert_eq!(count, 3);
}

// integration-tests/tests/pg/common-pt2.ts:2814
#[tokio::test]
async fn delete_composition_of_not_and_or_and() {
    let db = connect(
        r#"create temporary table users_1070 (id serial primary key, name text not null);
        create temporary table sessions_0 (
            id serial primary key,
            "userId" integer not null references users_1070 (id) on delete cascade,
            name text not null default ''
        );"#,
    )
    .await;
    let default_session_name = "Default Session";
    let base_session_name = "Base Scramble";
    let session_id = 1;
    let user_id = 1;

    let john = User1070 {
        id: user_id,
        name: "John".to_owned(),
    };
    db.insert(users_1070).values(&[john]).await.unwrap();
    let session = Session0 {
        id: session_id,
        user_id: 1,
        name: "some session".to_owned(),
    };
    db.insert(sessions_0).values(&[session]).await.unwrap();

    db.delete(sessions_0)
        .where_(and([
            eq(sessions_0.id, session_id),
            eq(sessions_0.user_id, user_id),
            not(or([
                eq(sessions_0.name, default_session_name),
                eq(sessions_0.name, base_session_name),
            ])),
        ]))
        .await
        .unwrap();
    let result = db.select(()).from(sessions_0).all().await.unwrap();

    assert_eq!(result, []);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "table_where_is_null")]
struct TableWhereIsNull {
    col1: Option<bool>,
    col2: Option<String>,
}

// integration-tests/tests/pg/common-pt2.ts:3621
#[tokio::test]
async fn where_with_is_null_in_it() {
    let db = connect("create temporary table table_where_is_null (col1 boolean, col2 text);").await;
    let table = table_where_is_null;
    let rows = [
        TableWhereIsNull {
            col1: Some(true),
            col2: None,
        },
        TableWhereIsNull {
            col1: Some(false),
            col2: Some("qwerty".to_owned()),
        },
    ];
    db.insert(table).values(&rows).await.unwrap();

    let query = || {
        db.select(())
            .from(table)
            .where_(eq(table.col1, is_null(table.col2)))
    };
    let (sql, params) = query().to_sql();
    assert_eq!(
        sql,
        r#"select "col1", "col2" from "table_where_is_null" where "table_where_is_null"."col1" = ("table_where_is_null"."col2" is null)"#
    );
    assert_eq!(params, []);
    let res = query().all().await.unwrap();
    assert_eq!(res, rows);
}

/// The table of both `time zones are preserved` tests. Drizzle has two modes for
/// a `timestamptz`, `string` (`tstz`) and `date` (`tstzdate`). Here both are a
/// `Timestamp`.
#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "tz_types")]
struct TzTypes {
    #[column(primary_key)]
    id: i32,
    timetz: TimeTz,
    arrtimetz: Vec<TimeTz>,
    mtxtimetz: Vec<Vec<TimeTz>>,
    tstz: Timestamp,
    arrtstz: Vec<Timestamp>,
    mtxtstz: Vec<Vec<Timestamp>>,
    tstzdate: Timestamp,
    arrtstzdate: Vec<Timestamp>,
}

const CREATE_TZ_TYPES: &str = "create temporary table tz_types (
    id integer primary key,
    timetz time with time zone not null,
    arrtimetz time with time zone[] not null,
    mtxtimetz time with time zone[][] not null,
    tstz timestamp(6) with time zone not null,
    arrtstz timestamp(6) with time zone[] not null,
    mtxtstz timestamp(6) with time zone[][] not null,
    tstzdate timestamp with time zone not null,
    arrtstzdate timestamp with time zone[] not null
);";

#[expect(clippy::unwrap_used, reason = "fixed literals that parse")]
fn tz_types_data() -> TzTypes {
    let noon = TimeTz::from_jiff(time(12, 0, 0, 500_000_000), offset(-2));
    let india = Offset::from_seconds(5 * 3600 + 30 * 60).unwrap();
    let night = TimeTz::from_jiff(time(23, 59, 59, 0), india);
    let winter: Timestamp = "2022-01-01 12:00:00.123456+02".parse().unwrap();
    let summer: Timestamp = "2022-06-01 00:00:00-05".parse().unwrap();
    let winter_date: Timestamp = "2022-01-01T10:00:00.123Z".parse().unwrap();
    let summer_date: Timestamp = "2022-06-01T05:00:00Z".parse().unwrap();
    TzTypes {
        id: 1,
        timetz: noon,
        arrtimetz: vec![noon, night],
        mtxtimetz: vec![vec![noon], vec![night]],
        tstz: winter,
        arrtstz: vec![winter, summer],
        mtxtstz: vec![vec![winter], vec![summer]],
        tstzdate: winter_date,
        arrtstzdate: vec![winter_date, summer_date],
    }
}

/// What Postgres prints for the columns that Drizzle reads as strings.
const TZ_TYPES_AS_TEXT: &str =
    "select concat_ws(' | ', timetz, arrtimetz, mtxtimetz, tstz, arrtstz, mtxtstz) from tz_types";

// integration-tests/tests/pg/common-pt2.ts:3815, with one list in place of its
// relational query.
#[tokio::test]
async fn time_zones_are_preserved() {
    let db = connect(&format!("{CREATE_TZ_TYPES} set time zone 'UTC';")).await;
    let row = tz_types_data();

    db.insert(tz_types).values(&row).await.unwrap();

    let rows = db.select(()).from(tz_types).all().await.unwrap();
    assert_eq!(rows, std::slice::from_ref(&row));
    let nested = read_as_one_list(&db, tz_types, &[]).await.unwrap();
    assert_eq!(nested, [row]);
    let text: Vec<(String,)> = db.query_raw(TZ_TYPES_AS_TEXT, &[]).await.unwrap();
    let expected = [
        "12:00:00.5-02",
        "{12:00:00.5-02,23:59:59+05:30}",
        "{{12:00:00.5-02},{23:59:59+05:30}}",
        "2022-01-01 10:00:00.123456+00",
        r#"{"2022-01-01 10:00:00.123456+00","2022-06-01 05:00:00+00"}"#,
        r#"{{"2022-01-01 10:00:00.123456+00"},{"2022-06-01 05:00:00+00"}}"#,
    ];
    assert_eq!(text, [(expected.join(" | "),)]);
}

// integration-tests/tests/pg/common-pt2.ts:3866, with one list in place of its
// relational query.
// Drizzle reads `tstz` as text in the session's time zone. A `Timestamp` is the
// same instant in every session, so only the text differs from the test above.
#[tokio::test]
async fn time_zones_are_preserved_non_utc_session() {
    let db = connect(CREATE_TZ_TYPES).await;
    let row = tz_types_data();

    db.transaction(async |tx| {
        tx.execute(sql!("set local time zone '-10'")).await?;

        tx.insert(tz_types).values(&row).await?;

        let rows = tx.select(()).from(tz_types).all().await?;
        assert_eq!(rows, std::slice::from_ref(&row));
        assert_eq!(read_as_one_list(tx, tz_types, &[]).await?, [row]);
        let text: Vec<(String,)> = tx.query_raw(TZ_TYPES_AS_TEXT, &[]).await?;
        let expected = [
            "12:00:00.5-02",
            "{12:00:00.5-02,23:59:59+05:30}",
            "{{12:00:00.5-02},{23:59:59+05:30}}",
            "2022-01-01 00:00:00.123456-10",
            r#"{"2022-01-01 00:00:00.123456-10","2022-05-31 19:00:00-10"}"#,
            r#"{{"2022-01-01 00:00:00.123456-10"},{"2022-05-31 19:00:00-10"}}"#,
        ];
        assert_eq!(text, [(expected.join(" | "),)]);
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "all_types_raw_jsons", ident = all_types_raw_jsons)]
struct AllTypesRawJsons {
    json: Option<serde_json::Value>,
    jsonb: Option<serde_json::Value>,
    arrjson: Option<Vec<serde_json::Value>>,
    arrjsonb: Option<Vec<serde_json::Value>>,
}

// integration-tests/tests/pg/common-pt2.ts:3921
#[tokio::test]
async fn raw_jsons() {
    let db = connect(
        "create temporary table all_types_raw_jsons (
            json json,
            jsonb jsonb,
            arrjson json[],
            arrjsonb jsonb[]
        );",
    )
    .await;
    let table = all_types_raw_jsons;
    let row = |number: i32, number_b: i32| AllTypesRawJsons {
        json: Some(json!({ "str": "strval", "arr": ["str", number] })),
        jsonb: Some(json!({ "str": "strvalb", "arr": ["strb", number_b] })),
        arrjson: Some(vec![json!({ "str": "strval", "arr": ["str", number] })]),
        arrjsonb: Some(vec![json!({ "str": "strvalb", "arr": ["strb", number_b] })]),
    };

    db.insert(table).values(&row(10, 11)).await.unwrap();
    let raw_data_1: Vec<AllTypesRawJsons> = db
        .execute(sql!("select * from {}", table))
        .rows()
        .await
        .unwrap();
    assert_eq!(raw_data_1, [row(10, 11)]);

    let updated = row(100, 110);
    db.update(table)
        .set(table.json, updated.json.clone())
        .set(table.jsonb, updated.jsonb.clone())
        .set(table.arrjson, updated.arrjson.clone())
        .set(table.arrjsonb, updated.arrjsonb.clone())
        .await
        .unwrap();
    let raw_data_2: Vec<AllTypesRawJsons> = db
        .execute(sql!("select * from {}", table))
        .rows()
        .await
        .unwrap();
    assert_eq!(raw_data_2, [updated]);
}

/// Drizzle's `jsonValues` (`integration-tests/tests/json-values.ts:3`)
/// without its last five, which test how JavaScript serializes a `Date`, a
/// `Buffer` and a `Uint8Array`. `None` is the entry `null`, a SQL `NULL`.
fn json_values() -> Vec<Option<serde_json::Value>> {
    vec![
        None,
        Some(json!({ "str": "strval", "arr": ["str", 10] })),
        Some(json!({})),
        Some(json!({ "nested": { "deep": [1, { "key": null }] } })),
        Some(json!([{ "key": "value", "num": 7 }, "v", "11", 5])),
        Some(json!([])),
        Some(json!(["str", 1])),
        Some(json!([1, "str"])),
        Some(json!([true, 1])),
        Some(json!([[false], [1, "str"]])),
        Some(json!(5)),
        Some(json!(0)),
        Some(json!(-2.25)),
        Some(json!(9_007_199_254_740_991_i64)),
        Some(json!("strval")),
        Some(json!("")),
        Some(json!("5")),
        Some(json!(r#"{"key":"value"}"#)),
        Some(json!("with \"quote\", \\ backslash\nand newline")),
        // Cyrillic `і`, `с`, `о` as in Drizzle, then a rocket.
        Some(json!("un\u{456}\u{441}\u{43e}de \u{1f680}")),
        Some(json!(true)),
        Some(json!(false)),
    ]
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "all_types_json", ident = all_types_json_table)]
struct AllTypesJson {
    #[column(primary_key)]
    id: i32,
    json: Option<serde_json::Value>,
    jsonb: Option<serde_json::Value>,
    arrjson: Option<Vec<serde_json::Value>>,
    arrjsonb: Option<Vec<serde_json::Value>>,
}

// integration-tests/tests/pg/common-pt2.ts:4091
#[tokio::test]
async fn all_types_json() {
    let db = connect(
        "create temporary table all_types_json (
            id integer primary key,
            json json,
            jsonb jsonb,
            arrjson json[],
            arrjsonb jsonb[]
        );",
    )
    .await;
    let table = all_types_json_table;
    // Drizzle's `jsonRows`: each value in both scalar columns, and as the
    // one element of both array columns.
    let rows: Vec<AllTypesJson> = json_values()
        .into_iter()
        .zip(0..)
        .map(|(value, id)| AllTypesJson {
            id,
            json: value.clone(),
            jsonb: value.clone(),
            arrjson: value.clone().map(|value| vec![value]),
            arrjsonb: value.map(|value| vec![value]),
        })
        .collect();

    db.insert(table).values(&rows).await.unwrap();

    // JSON text as the database stores it, read without decoding.
    let stored = db
        .select((
            table.id,
            sql!(Option<String>, "{}::text", table.json),
            sql!(Option<String>, "{}::text", table.jsonb),
            sql!(Option<String>, "array_to_json({})::text", table.arrjson),
            sql!(Option<String>, "array_to_json({})::text", table.arrjsonb),
        ))
        .from(table)
        .order_by(table.id)
        .all()
        .await
        .unwrap();
    // Drizzle's `parseStoredJson`.
    let parse = |text: Option<String>| -> Option<serde_json::Value> {
        text.map(|text| serde_json::from_str(&text).unwrap())
    };
    let stored: Vec<_> = stored
        .into_iter()
        .map(|(id, json, jsonb, arrjson, arrjsonb)| {
            (
                id,
                parse(json),
                parse(jsonb),
                parse(arrjson),
                parse(arrjsonb),
            )
        })
        .collect();
    let expected_stored: Vec<_> = rows
        .iter()
        .map(|row| {
            (
                row.id,
                row.json.clone(),
                row.jsonb.clone(),
                row.arrjson.clone().map(serde_json::Value::Array),
                row.arrjsonb.clone().map(serde_json::Value::Array),
            )
        })
        .collect();

    let selected = db
        .select(())
        .from(table)
        .order_by(asc(table.id))
        .all()
        .await
        .unwrap();
    assert_eq!(selected, rows);
    assert_eq!(stored, expected_stored);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "table_jsonb", ident = table_jsonb)]
struct TableJsonb {
    col1: Option<serde_json::Value>,
    col2: Option<serde_json::Value>,
}

// integration-tests/tests/pg/common-pt2.ts:4119
#[tokio::test]
async fn select_string_from_jsonb_json_column() {
    let db = connect("create temporary table table_jsonb (col1 jsonb, col2 json);").await;
    // Drizzle's strings `'10.5'` and `'10.6'`: JSON strings, not numbers.
    let row = TableJsonb {
        col1: Some(json!("10.5")),
        col2: Some(json!("10.6")),
    };

    db.insert(table_jsonb).values(&row).await.unwrap();

    let res = db.select(()).from(table_jsonb).all().await.unwrap();
    assert_eq!(res, [row]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_112", ident = users_112)]
struct User112 {
    #[column(primary_key)]
    id: i64,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:4132
#[tokio::test]
async fn select_with_bigint_array_in_in_array() {
    let db =
        connect("create temporary table users_112 (id bigint primary key, name text not null);")
            .await;
    let user = |id: i64, name: &str| User112 {
        id,
        name: name.to_owned(),
    };
    db.insert(users_112)
        .values(&[user(1, "John"), user(2, "Jane"), user(i64::MAX, "Jane")])
        .await
        .unwrap();

    let result = db
        .select((users_112.name,))
        .from(users_112)
        .where_(in_array(users_112.id, [i64::MAX, 2]))
        .all()
        .await
        .unwrap();

    assert_eq!(result, [("Jane".to_owned(),), ("Jane".to_owned(),)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "table1", ident = table1)]
struct Table1 {
    id: Option<i32>,
    row_created_at: jiff::civil::DateTime,
}

// integration-tests/tests/pg/common-pt2.ts:4414
// Skipped in Drizzle: a JS `Date` keeps milliseconds and Postgres keeps
// microseconds. A jiff `DateTime` keeps both.
#[tokio::test]
async fn db_js_timestamp_comparison() {
    let db = connect(
        "create temporary table table1 (id integer, row_created_at timestamp not null default now());",
    )
    .await;

    db.insert(table1)
        .values(&PartialRow::new(table1).set(table1.id, Some(1)))
        .await
        .unwrap();
    let result1 = db.select(()).from(table1).all().await.unwrap();
    let row_created_at = result1[0].row_created_at;

    let result2 = db
        .select((table1.id,))
        .from(table1)
        .where_(eq(table1.row_created_at, row_created_at))
        .all()
        .await
        .unwrap();

    assert_eq!(result2, [(Some(1),)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "issue1603_orgs", ident = issue1603_orgs)]
struct Issue1603Org {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "issue1603_branding", ident = issue1603_branding)]
struct Issue1603Branding {
    #[column(primary_key)]
    id: i32,
    org_id: Option<i32>,
    logo: Option<String>,
    panel_background: Option<String>,
}

// integration-tests/tests/pg/common-pt2.ts:4546
#[tokio::test]
async fn nested_partial_select_left_join_null_first_column() {
    let db = connect(
        "create temporary table issue1603_orgs (id integer primary key, name text not null);
        create temporary table issue1603_branding (
            id integer primary key,
            org_id integer references issue1603_orgs(id),
            logo text,
            panel_background text
        );
        insert into issue1603_orgs values (1, 'Acme'), (2, 'NoBranding');
        insert into issue1603_branding values (1, 1, null, '#1a8cff');",
    )
    .await;
    let org_with_branding = |id| {
        db.select((
            issue1603_orgs.name,
            (issue1603_branding.logo, issue1603_branding.panel_background),
        ))
        .from(issue1603_orgs)
        .left_join(
            issue1603_branding,
            eq(issue1603_orgs.id, issue1603_branding.org_id),
        )
        .where_(eq(issue1603_orgs.id, id))
    };

    let with_branding = org_with_branding(1).all().await.unwrap();
    let without_branding = org_with_branding(2).all().await.unwrap();

    assert_eq!(
        with_branding,
        [("Acme".to_owned(), Some((None, Some("#1a8cff".to_owned()))))]
    );
    assert_eq!(without_branding, [("NoBranding".to_owned(), None)]);
}

/// Drizzle's `mappersDate`, 2026-04-02T00:00:00Z.
const MAPPERS_DATE: Timestamp = Timestamp::constant(1_775_088_000, 0);

#[derive(Debug, PartialEq, Table)]
#[table(name = "mappers_users_1", ident = mappers_users_1)]
struct MappersUser1 {
    #[column(primary_key)]
    id: i64,
    name: String,
    created_at: Timestamp,
    is_banned: Option<bool>,
}

// integration-tests/tests/pg/common-pt2.ts:4620
#[tokio::test]
async fn mappers_simple_select_no_rows() {
    let db = connect(
        "create temporary table mappers_users_1 (
            id bigint primary key,
            name text not null,
            created_at timestamptz not null,
            is_banned boolean
        );",
    )
    .await;

    let result = db.select(()).from(mappers_users_1).all().await.unwrap();

    assert_eq!(result, []);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "mappers_users_2", ident = mappers_users_2)]
struct MappersUser2 {
    #[column(primary_key)]
    id: i64,
    name: String,
    created_at: Timestamp,
    is_banned: Option<bool>,
}

// integration-tests/tests/pg/common-pt2.ts:4638
#[tokio::test]
async fn mappers_select_nothing_to_decode_text() {
    let db = connect(
        "create temporary table mappers_users_2 (
            id bigint primary key,
            name text not null,
            created_at timestamptz not null,
            is_banned boolean
        );",
    )
    .await;
    db.insert(mappers_users_2)
        .values(&MappersUser2 {
            id: 1,
            name: "First".to_owned(),
            created_at: MAPPERS_DATE,
            is_banned: None,
        })
        .await
        .unwrap();

    let selected = db
        .select((mappers_users_2.name,))
        .from(mappers_users_2)
        .all()
        .await
        .unwrap();

    assert_eq!(selected, [("First".to_owned(),)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "mappers_users_3", ident = mappers_users_3)]
struct MappersUser3 {
    #[column(primary_key)]
    id: i64,
    name: String,
    created_at: Timestamp,
    is_banned: Option<bool>,
}

// integration-tests/tests/pg/common-pt2.ts:4662
#[tokio::test]
async fn mappers_select_nothing_to_decode_null() {
    let db = connect(
        "create temporary table mappers_users_3 (
            id bigint primary key,
            name text not null,
            created_at timestamptz not null,
            is_banned boolean
        );",
    )
    .await;
    db.insert(mappers_users_3)
        .values(&MappersUser3 {
            id: 1,
            name: "First".to_owned(),
            created_at: MAPPERS_DATE,
            is_banned: None,
        })
        .await
        .unwrap();

    let selected = db
        .select((mappers_users_3.is_banned,))
        .from(mappers_users_3)
        .all()
        .await
        .unwrap();

    assert_eq!(selected, [(None,)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "mappers_users_4", ident = mappers_users_4)]
struct MappersUser4 {
    #[column(primary_key)]
    id: i64,
    name: String,
    created_at: Timestamp,
    is_banned: Option<bool>,
}

// integration-tests/tests/pg/common-pt2.ts:4686
#[tokio::test]
async fn mappers_insert_returning_all_select_update_returning_delete_returning() {
    let db = connect(
        "create temporary table mappers_users_4 (
            id bigint primary key,
            name text not null,
            created_at timestamptz not null,
            is_banned boolean
        );",
    )
    .await;
    let new_user = |id: i64, name: &str| {
        PartialRow::new(mappers_users_4)
            .set(mappers_users_4.id, id)
            .set(mappers_users_4.name, name)
            .set(mappers_users_4.created_at, MAPPERS_DATE)
    };
    let user = |id, name: &str, is_banned| MappersUser4 {
        id,
        name: name.to_owned(),
        created_at: MAPPERS_DATE,
        is_banned,
    };

    let inserted = db
        .insert(mappers_users_4)
        .values(&[
            new_user(1, "First"),
            new_user(2, "Second").set(mappers_users_4.is_banned, Some(true)),
            new_user(3, "Third"),
        ])
        .returning()
        .await
        .unwrap();
    let selected = db.select(()).from(mappers_users_4).all().await.unwrap();
    let updated = db
        .update(mappers_users_4)
        .set(mappers_users_4.is_banned, Some(false))
        .where_(eq(mappers_users_4.id, 2))
        .returning()
        .await
        .unwrap();
    let mut deleted = db.delete(mappers_users_4).returning().await.unwrap();

    let all = [
        user(1, "First", None),
        user(2, "Second", Some(true)),
        user(3, "Third", None),
    ];
    assert_eq!(inserted, all);
    assert_eq!(selected, all);
    assert_eq!(updated, [user(2, "Second", Some(false))]);
    // Drizzle's `arrayContaining`: the order of deleted rows is not fixed.
    deleted.sort_by_key(|row| row.id);
    assert_eq!(
        deleted,
        [
            user(1, "First", None),
            user(2, "Second", Some(false)),
            user(3, "Third", None),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "mappers_users_5", ident = mappers_users_5)]
struct MappersUser5 {
    #[column(primary_key)]
    id: i64,
    name: String,
    created_at: Timestamp,
    is_banned: Option<bool>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "mappers_posts_1", ident = mappers_posts_1)]
struct MappersPost1 {
    #[column(primary_key)]
    id: i32,
    author_id: Option<i64>,
    content: Option<String>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "mappers_notes_1", ident = mappers_notes_1)]
struct MappersNote1 {
    #[column(primary_key)]
    id: i32,
    owner_id: Option<i64>,
    body: Option<String>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "internal_staff_qm1", ident = internal_staff_qm1)]
struct InternalStaffQm1 {
    #[column(primary_key)]
    user_id: i32,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "ticket_qm1", ident = ticket_qm1)]
struct TicketQm1 {
    staff_id: i32,
}

/// A staff member with their user. Drizzle nests the rows of the two tables,
/// here one struct holds the columns of both (decision #86).
#[derive(Debug, PartialEq, Table)]
#[table(subquery, name = "internal_staff")]
struct StaffWithUser {
    user_id: i32,
    id: Option<i64>,
    name: Option<String>,
    created_at: Option<Timestamp>,
    is_banned: Option<bool>,
}

/// The row of [`StaffWithUser`] for a staff member with a user.
fn staff_with_user(id: i32, name: &str, is_banned: Option<bool>) -> StaffWithUser {
    StaffWithUser {
        user_id: id,
        id: Some(i64::from(id)),
        name: Some(name.to_owned()),
        created_at: Some(MAPPERS_DATE),
        is_banned,
    }
}

/// Every user with their post, or without one.
fn users_with_posts<C: ColumnList>(
    db: &Database,
    columns: C,
) -> Select<(MappersUser5Table, Option<MappersPost1Table>), &Database, C> {
    db.select(columns)
        .from(mappers_users_5)
        .left_join(
            mappers_posts_1,
            eq(mappers_users_5.id, mappers_posts_1.author_id),
        )
        .order_by(mappers_users_5.id)
}

/// Only the users who have a post.
fn users_who_post<C: ColumnList>(
    db: &Database,
    columns: C,
) -> Select<(MappersUser5Table, MappersPost1Table), &Database, C> {
    db.select(columns).from(mappers_users_5).inner_join(
        mappers_posts_1,
        eq(mappers_users_5.id, mappers_posts_1.author_id),
    )
}

// integration-tests/tests/pg/common-pt2.ts:4778
// Drizzle relies on the insertion order, and `order_by` makes it certain.
#[tokio::test]
async fn mappers_select_complex_selections() {
    let db = connect(
        "create temporary table mappers_users_5 (
            id bigint primary key,
            name text not null,
            created_at timestamptz not null,
            is_banned boolean
        );
        create temporary table mappers_posts_1 (
            id integer primary key,
            author_id bigint references mappers_users_5(id),
            content text
        );
        create temporary table mappers_notes_1 (
            id integer primary key,
            owner_id bigint references mappers_users_5(id),
            body text
        );
        insert into mappers_users_5 values
            (1, 'First', '2026-04-02T00:00:00Z', null),
            (2, 'Second', '2026-04-02T00:00:00Z', true),
            (3, 'Third', '2026-04-02T00:00:00Z', null);
        insert into mappers_posts_1 values (1, 1, 'p1');
        create temporary table internal_staff_qm1 (user_id integer primary key);
        create temporary table ticket_qm1 (staff_id integer not null);
        insert into internal_staff_qm1 values (1), (2);
        insert into ticket_qm1 values (1), (2);
        insert into mappers_notes_1 values (1, 1, null), (2, 2, 'n2');",
    )
    .await;
    let users = mappers_users_5;
    let posts = mappers_posts_1;
    let notes = mappers_notes_1;
    let user = |id, name: &str, is_banned| MappersUser5 {
        id,
        name: name.to_owned(),
        created_at: MAPPERS_DATE,
        is_banned,
    };
    let post = || MappersPost1 {
        id: 1,
        author_id: Some(1),
        content: Some("p1".to_owned()),
    };
    let selected1 = users_with_posts(&db, (users, posts)).all().await.unwrap();
    assert_eq!(
        selected1,
        [
            (user(1, "First", None), Some(post())),
            (user(2, "Second", Some(true)), None),
            (user(3, "Third", None), None),
        ]
    );

    let selected2 = users_who_post(&db, (users, posts)).all().await.unwrap();
    assert_eq!(selected2, [(user(1, "First", None), post())]);

    let flat = (
        users.id,
        posts.id,
        users.name,
        users.is_banned,
        posts.content,
        users.created_at,
    );
    let selected3 = users_with_posts(&db, flat).all().await.unwrap();
    assert_eq!(
        selected3,
        [
            (
                1,
                Some(1),
                "First".to_owned(),
                None,
                Some("p1".to_owned()),
                MAPPERS_DATE,
            ),
            (2, None, "Second".to_owned(), Some(true), None, MAPPERS_DATE),
            (3, None, "Third".to_owned(), None, None, MAPPERS_DATE),
        ]
    );

    let selected4 = users_who_post(&db, flat).all().await.unwrap();
    assert_eq!(
        selected4,
        [(
            1,
            1,
            "First".to_owned(),
            None,
            Some("p1".to_owned()),
            MAPPERS_DATE,
        )]
    );

    // The constant keeps the group of a missing post from being all `NULL`.
    // Drizzle then returns `id: null`, which its type denies. Here it is an
    // error (decision #77).
    let selected5 = users_with_posts(
        &db,
        (
            (users.id, users.name, sql!(i32, "1")),
            (posts.id, posts.author_id, posts.content, sql!(i32, "1")),
        ),
    )
    .all()
    .await;
    assert_eq!(
        selected5.unwrap_err().to_string(),
        "cannot decode column `id`: unexpected NULL, decode a nullable column into `Option<_>`"
    );

    let staff = db
        .select((
            internal_staff_qm1.user_id,
            users.id,
            users.name,
            users.created_at,
            users.is_banned,
        ))
        .from(internal_staff_qm1)
        // `eq` does not compare an `i32` with an `i64`.
        .left_join(users, sql!("{} = {}", internal_staff_qm1.user_id, users.id))
        .as_(internal_staff);
    let selected6 = db
        .select(())
        .from(ticket_qm1)
        .left_join(staff, eq(internal_staff.user_id, ticket_qm1.staff_id))
        .order_by(ticket_qm1.staff_id)
        .all()
        .await
        .unwrap();
    assert_eq!(
        selected6,
        [
            (
                TicketQm1 { staff_id: 1 },
                Some(staff_with_user(1, "First", None))
            ),
            (
                TicketQm1 { staff_id: 2 },
                Some(staff_with_user(2, "Second", Some(true)))
            ),
        ]
    );

    let selected7 = db
        .select(((users.id,), (notes.owner_id, notes.body)))
        .from(users)
        .left_join(notes, eq(users.id, notes.owner_id))
        .order_by(users.id)
        .all()
        .await
        .unwrap();
    assert_eq!(
        selected7,
        [
            ((1,), Some((Some(1), None))),
            ((2,), Some((Some(2), Some("n2".to_owned())))),
            ((3,), None),
        ]
    );

    let selected8 = users_with_posts(
        &db,
        (
            (users.id,),
            (
                posts.id,
                posts.author_id,
                posts.content,
                sql!(Option<String>, "null"),
            ),
        ),
    )
    .all()
    .await
    .unwrap();
    assert_eq!(
        selected8,
        [
            ((1,), Some((1, Some(1), Some("p1".to_owned()), None))),
            ((2,), None),
            ((3,), None),
        ]
    );
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "mappers_users_6", ident = mappers_users_6)]
struct MappersUser6 {
    #[column(primary_key)]
    id: i64,
    name: String,
    created_at: Timestamp,
    is_banned: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "mappers_posts_2", ident = mappers_posts_2)]
struct MappersPost2 {
    #[column(primary_key)]
    id: i32,
    author_id: Option<i64>,
    content: Option<String>,
}

/// The relation `post` of a user, with its `extras`.
#[derive(Debug, Clone, PartialEq, Table)]
#[table(subquery, name = "post", ident = post_with_extras)]
struct PostWithExtras {
    id: i32,
    author_id: Option<i64>,
    content: Option<String>,
    sql: i32,
    sql_wrapper: i32,
}

/// The relation `author` of a post, with its `extras`.
#[derive(Debug, Clone, PartialEq, Table)]
#[table(subquery, name = "post_author", ident = author_with_extras)]
struct AuthorWithExtras {
    id: i64,
    name: String,
    created_at: Timestamp,
    is_banned: Option<bool>,
    sql: i32,
    sql_wrapper: i32,
}

/// The relation `posts` of a user, which is one post in Drizzle's test too.
struct Posts;

impl Alias for Posts {
    const NAME: &'static str = "posts";
}

struct PostsAuthor;

impl Alias for PostsAuthor {
    const NAME: &'static str = "posts_author";
}

/// The relation `authors` of a post, a list.
struct Authors;

impl Alias for Authors {
    const NAME: &'static str = "authors";
}

fn select_1<S>() -> Expr<i32, S> {
    sql!(i32, "(select 1)")
}

fn select_2<S>() -> Expr<i32, S> {
    sql!(i32, "(select 2)")
}

// integration-tests/tests/pg/common-pt2.ts:5072
// `author_id` is not unique, so a relation to one post is a lateral join with a
// limit, as in Drizzle (decision #171). A post has at most one author, a left join.
// The two lists of authors belong to the posts of the row (decision #174).
// Drizzle relies on the insertion order, and `order_by` makes it certain.
#[tokio::test]
async fn mappers_relational() {
    let db = connect(
        "create temporary table mappers_users_6 (
            id bigint primary key,
            name text not null,
            created_at timestamptz not null,
            is_banned boolean
        );
        create temporary table mappers_posts_2 (
            id integer primary key,
            author_id bigint references mappers_users_6(id),
            content text
        );",
    )
    .await;
    let users = mappers_users_6;
    let posts = mappers_posts_2;
    let all_users = || db.select(()).from(users).order_by(users.id);

    assert_eq!(all_users().limit(1).optional().await.unwrap(), None);
    assert_eq!(all_users().all().await.unwrap(), []);

    let user = |id, name: &str, is_banned| MappersUser6 {
        id,
        name: name.to_owned(),
        created_at: MAPPERS_DATE,
        is_banned,
    };
    let first = user(1, "First", None);
    let second = user(2, "Second", Some(true));
    let third = user(3, "Third", None);
    let inserted = [first.clone(), second.clone(), third.clone()];
    db.insert(users).values(&inserted).await.unwrap();
    db.insert(posts)
        .values(&MappersPost2 {
            id: 1,
            author_id: Some(1),
            content: Some("p1".to_owned()),
        })
        .await
        .unwrap();

    assert_eq!(
        all_users().limit(1).optional().await.unwrap(),
        Some(first.clone())
    );
    assert_eq!(all_users().all().await.unwrap(), inserted);

    let users_with_extras = || {
        db.select((users, select_1(), select_2()))
            .from(users)
            .order_by(users.id)
    };
    let with_extras = inserted.clone().map(|user| (user, 1, 2));
    assert_eq!(
        users_with_extras().limit(1).optional().await.unwrap(),
        Some((first.clone(), 1, 2))
    );
    assert_eq!(users_with_extras().all().await.unwrap(), with_extras);

    let post = post_with_extras;
    let post_author = author_with_extras;
    let posts_relation = post_with_extras.alias::<Posts>();
    let posts_author = author_with_extras.alias::<PostsAuthor>();
    let authors = users.alias::<Authors>();
    let select_post = || {
        select((
            posts.id,
            posts.author_id,
            posts.content,
            select_1(),
            select_2(),
        ))
        .from(posts)
        .correlated_with(users)
        .where_(eq(posts.author_id, users.id))
        .limit(1)
    };
    let select_author = || {
        select((
            users.id,
            users.name,
            users.created_at,
            users.is_banned,
            select_1(),
            select_2(),
        ))
        .from(users)
    };
    let select_authors = || select((authors, select_1(), select_2())).from(authors);
    let nested = || {
        db.select((
            users,
            select_1(),
            select_2(),
            post,
            post_author,
            posts_relation,
            posts_author,
        ))
        .from(users)
        .left_join_lateral(select_post().as_(post), sql!("true"))
        .left_join(
            select_author().where_(sql!("false")).as_(post_author),
            eq(post_author.id, post.author_id),
        )
        .left_join_lateral(select_post().as_(posts_relation), sql!("true"))
        .left_join(
            select_author().as_(posts_author),
            eq(posts_author.id, posts_relation.author_id),
        )
        .with_many(
            select_authors().where_(sql!("false")),
            eq(authors.id, post.author_id),
        )
        .with_many(select_authors(), eq(authors.id, posts_relation.author_id))
        .order_by(users.id)
    };

    let nested1 = nested().limit(1).optional().await.unwrap();
    let nested2 = nested().all().await.unwrap();

    let expected_post = PostWithExtras {
        id: 1,
        author_id: Some(1),
        content: Some("p1".to_owned()),
        sql: 1,
        sql_wrapper: 2,
    };
    let expected_author = AuthorWithExtras {
        id: 1,
        name: "First".to_owned(),
        created_at: MAPPERS_DATE,
        is_banned: None,
        sql: 1,
        sql_wrapper: 2,
    };
    let first_with_relations = (
        (
            (
                first.clone(),
                1,
                2,
                Some(expected_post.clone()),
                None,
                Some(expected_post),
                Some(expected_author),
            ),
            vec![],
        ),
        vec![(first, 1, 2)],
    );
    let without_relations = |user| (((user, 1, 2, None, None, None, None), vec![]), vec![]);
    assert_eq!(nested1, Some(first_with_relations.clone()));
    assert_eq!(
        nested2,
        [
            first_with_relations,
            without_relations(second),
            without_relations(third),
        ]
    );
}

// integration-tests/tests/pg/common-pt2.ts:6273
#[tokio::test]
async fn query_error_wrapping() {
    let db = connect(
        "create temporary table users_error_wrap (id integer primary key, name text not null);",
    )
    .await;

    let rows = [
        UserErrorWrap {
            id: 1,
            name: "First".to_owned(),
        },
        UserErrorWrap {
            id: 1,
            name: "Second".to_owned(),
        },
    ];
    let error = db.insert(users_error_wrap).values(&rows).await.unwrap_err();

    // Drizzle checks for its own `DrizzleQueryError`. Here it is the driver's `Error`.
    let error = postgres_error(error);
    assert_eq!(error.code(), Some(&SqlState::UNIQUE_VIOLATION));
}

/// The query of both `Query error params` cases. Drizzle can be configured to
/// print the parameters. Here they are never in the message (decision #69).
async fn select_from_missing_table<D: Session>(db: &D) -> Result<u64, D::Error> {
    db.execute(sql!(
        "select * from params_in_errors_missing where id = {}",
        "S3CRET"
    ))
    .await
}

const MISSING_TABLE_MESSAGE: &str = "relation \"params_in_errors_missing\" does not exist \
    (failed query: select * from params_in_errors_missing where id = $1)";

// common-pt2.ts:6285
#[tokio::test]
async fn query_error_params() {
    let db = connect("").await;

    let error = select_from_missing_table(&db).await.unwrap_err();

    assert!(matches!(error, Error::Postgres(_)), "{error:?}");
    assert_eq!(error.to_string(), MISSING_TABLE_MESSAGE);
}

// common-pt2.ts:6301
#[tokio::test]
async fn query_error_params_transaction() {
    let db = connect("").await;

    let error: Error = db
        .transaction(async |tx| select_from_missing_table(tx).await)
        .await
        .unwrap_err();

    assert!(matches!(error, Error::Postgres(_)), "{error:?}");
    assert_eq!(error.to_string(), MISSING_TABLE_MESSAGE);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "mappers_users_dn", ident = mappers_users_dn)]
struct MappersUserDn {
    #[column(primary_key)]
    id: i64,
    name: String,
    created_at: Timestamp,
    is_banned: Option<bool>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "internal_staff_qm_dn", ident = internal_staff_qm_dn)]
struct InternalStaffQmDn {
    #[column(primary_key)]
    user_id: i32,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "ticket_qm_dn", ident = ticket_qm_dn)]
struct TicketQmDn {
    staff_id: i32,
}

// integration-tests/tests/pg/common-pt2.ts:6317
// Drizzle relies on the insertion order, and `order_by` makes it certain.
#[tokio::test]
async fn mappers_deep_nullification() {
    let db = connect(
        "create temporary table mappers_users_dn (
            id bigint primary key,
            name text not null,
            created_at timestamptz not null,
            is_banned boolean
        );
        create temporary table internal_staff_qm_dn (user_id integer primary key);
        create temporary table ticket_qm_dn (staff_id integer not null);",
    )
    .await;
    let users = mappers_users_dn;
    let user = |id, name: &str, is_banned| MappersUserDn {
        id,
        name: name.to_owned(),
        created_at: MAPPERS_DATE,
        is_banned,
    };
    db.insert(users)
        .values(&[
            user(1, "First", None),
            user(2, "Second", Some(true)),
            user(3, "Third", None),
        ])
        .await
        .unwrap();
    db.insert(internal_staff_qm_dn)
        .values(&[1, 2].map(|user_id| InternalStaffQmDn { user_id }))
        .await
        .unwrap();
    db.insert(ticket_qm_dn)
        .values(&[1, 2, 3].map(|staff_id| TicketQmDn { staff_id }))
        .await
        .unwrap();

    let staff = db
        .select((
            internal_staff_qm_dn.user_id,
            users.id,
            users.name,
            users.created_at,
            users.is_banned,
        ))
        .from(internal_staff_qm_dn)
        // `eq` does not compare an `i32` with an `i64`.
        .left_join(
            users,
            sql!("{} = {}", internal_staff_qm_dn.user_id, users.id),
        )
        .as_(internal_staff);
    let selected = db
        .select(())
        .from(ticket_qm_dn)
        .left_join(staff, eq(internal_staff.user_id, ticket_qm_dn.staff_id))
        .order_by(ticket_qm_dn.staff_id)
        .all()
        .await
        .unwrap();

    assert_eq!(
        selected,
        [
            (
                TicketQmDn { staff_id: 1 },
                Some(staff_with_user(1, "First", None))
            ),
            (
                TicketQmDn { staff_id: 2 },
                Some(staff_with_user(2, "Second", Some(true)))
            ),
            (TicketQmDn { staff_id: 3 }, None),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_cs_join_1", ident = users_cs_join_1)]
struct UserCsJoin1 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "cs_join_1", name = "users_cs_join_1", ident = cs_join_1_users)]
struct CsJoin1User {
    #[column(primary_key)]
    id: i32,
    name: String,
}

/// The alias `users2`, after Drizzle's variable for the second table.
struct Users2;

impl Alias for Users2 {
    const NAME: &'static str = "users2";
}

// integration-tests/tests/pg/common-pt2.ts:7074
// Skipped in Drizzle, because Postgres rejects its SQL: `"users_cs_join_1"."id"`
// is ambiguous. Here the join needs an alias to compile (decision #78).
// Drizzle relies on the insertion order, and `order_by` makes it certain.
#[tokio::test]
async fn same_table_name_joined_between_schemas() {
    let db = connect(
        "create temporary table users_cs_join_1 (id integer primary key, name text not null);
        begin;
        create schema cs_join_1;
        create table cs_join_1.users_cs_join_1 (id integer primary key, name text not null);",
    )
    .await;
    let first = || "First".to_owned();
    let second = || "Second".to_owned();
    db.insert(users_cs_join_1)
        .values(&[
            UserCsJoin1 {
                id: 1,
                name: first(),
            },
            UserCsJoin1 {
                id: 2,
                name: second(),
            },
        ])
        .await
        .unwrap();
    db.insert(cs_join_1_users)
        .values(&CsJoin1User {
            id: 1,
            name: first(),
        })
        .await
        .unwrap();

    let users2 = cs_join_1_users.alias::<Users2>();
    let res: Vec<(UserCsJoin1, Option<CsJoin1User>)> = db
        .select(())
        .from(users_cs_join_1)
        .left_join(users2, eq(users_cs_join_1.id, users2.id))
        .order_by(users_cs_join_1.id)
        .all()
        .await
        .unwrap();

    assert_eq!(
        res,
        [
            (
                UserCsJoin1 {
                    id: 1,
                    name: first(),
                },
                Some(CsJoin1User {
                    id: 1,
                    name: first(),
                }),
            ),
            (
                UserCsJoin1 {
                    id: 2,
                    name: second(),
                },
                None,
            ),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema", name = "users_113", ident = my_schema_users_113)]
struct MySchemaUser113 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:4159
#[tokio::test]
async fn my_schema_select_with_for() {
    // Never committed, as in `my_schema_update_with_returning_partial`.
    let db = connect(
        r#"begin;
        create schema "mySchema";
        create table "mySchema".users_113 (id integer primary key, name text not null);
        insert into "mySchema".users_113 values (1, 'John'), (2, 'Jane');"#,
    )
    .await;

    let query = db
        .select((my_schema_users_113.name,))
        .from(my_schema_users_113)
        .for_(RowLock::update().of(my_schema_users_113));

    assert_eq!(
        query.to_sql().0,
        r#"select "name" from "mySchema"."users_113" for update of "users_113""#
    );
    let result = query.all().await.unwrap();
    assert_eq!(result, [("John".to_owned(),), ("Jane".to_owned(),)]);
}

/// The CTE of the `.. as cte` cases, for whole rows of a table.
struct Sq;

impl Alias for Sq {
    const NAME: &'static str = "sq";
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_40", ident = users_40)]
struct User40 {
    id: i32,
    name: String,
}

/// The rows of `sq2`, which lists the columns that it returns.
#[derive(Debug, PartialEq, Table)]
#[table(subquery, name = "sq", ident = inserted_user)]
struct InsertedUser {
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:2701
#[tokio::test]
async fn insert_as_cte() {
    let db = connect("create temporary table users_40 (id serial primary key, name text not null)")
        .await;

    let new_user = |name: &str| {
        let row = PartialRow::new(users_40).set(users_40.name, name);
        db.insert(users_40).values(&row)
    };
    let john = users_40.cte_alias::<Sq>();
    let sq1 = new_user("John").returning().as_cte(john);
    let result1 = db.with([sq1.clone()]).select(()).from(cte(john));
    let result2 = db.with([sq1]).select((john.id,)).from(cte(john));

    let sq2 = new_user("Jane")
        .returning_columns((users_40.id, users_40.name))
        .as_cte(inserted_user);
    let result3 = db.with([sq2.clone()]).select(()).from(cte(inserted_user));
    let result4 = db
        .with([sq2])
        .select((inserted_user.name,))
        .from(cte(inserted_user));

    assert_eq!(
        result1.all().await.unwrap(),
        [User40 {
            id: 1,
            name: "John".to_owned(),
        }]
    );
    assert_eq!(result2.all().await.unwrap(), [(2,)]);
    assert_eq!(
        result3.all().await.unwrap(),
        [InsertedUser {
            id: 3,
            name: "Jane".to_owned(),
        }]
    );
    assert_eq!(result4.all().await.unwrap(), [("Jane".to_owned(),)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_41", ident = users_41)]
struct User41 {
    id: i32,
    name: String,
    age: i32,
}

#[derive(Debug, PartialEq, Table)]
#[table(subquery, name = "sq", ident = updated_user)]
struct UpdatedUser {
    name: String,
    age: i32,
}

// integration-tests/tests/pg/common-pt2.ts:2732
#[tokio::test]
async fn update_as_cte() {
    let db = connect(
        "create temporary table users_41 (
            id serial primary key,
            name text not null,
            age integer not null
        );
        insert into users_41 (name, age) values ('John', 30), ('Jane', 30);",
    )
    .await;

    let john = users_41.cte_alias::<Sq>();
    let sq1 = db
        .update(users_41)
        .set(users_41.age, 25)
        .where_(eq(users_41.name, "John"))
        .returning()
        .as_cte(john);
    let result1 = db
        .with([sq1.clone()])
        .select(())
        .from(cte(john))
        .all()
        .await
        .unwrap();
    db.update(users_41).set(users_41.age, 30).await.unwrap();
    let result2 = db
        .with([sq1])
        .select((john.age,))
        .from(cte(john))
        .all()
        .await
        .unwrap();

    let sq2 = db
        .update(users_41)
        .set(users_41.age, 20)
        .where_(eq(users_41.name, "Jane"))
        .returning_columns((users_41.name, users_41.age))
        .as_cte(updated_user);
    let result3 = db
        .with([sq2.clone()])
        .select(())
        .from(cte(updated_user))
        .all()
        .await
        .unwrap();
    db.update(users_41).set(users_41.age, 30).await.unwrap();
    let result4 = db
        .with([sq2])
        .select((updated_user.age,))
        .from(cte(updated_user))
        .all()
        .await
        .unwrap();

    assert_eq!(
        result1,
        [User41 {
            id: 1,
            name: "John".to_owned(),
            age: 25,
        }]
    );
    assert_eq!(result2, [(25,)]);
    assert_eq!(
        result3,
        [UpdatedUser {
            name: "Jane".to_owned(),
            age: 20,
        }]
    );
    assert_eq!(result4, [(20,)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_107", ident = users_107)]
struct User107 {
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(subquery, name = "sq", ident = deleted_user)]
struct DeletedUser {
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:2778
#[tokio::test]
async fn delete_as_cte() {
    let db = connect(
        "create temporary table users_107 (id serial primary key, name text not null);
        insert into users_107 (name) values ('John'), ('Jane');",
    )
    .await;
    let new_user = |name: &str| PartialRow::new(users_107).set(users_107.name, name);

    let john = users_107.cte_alias::<Sq>();
    let sq1 = db
        .delete(users_107)
        .where_(eq(users_107.name, "John"))
        .returning()
        .as_cte(john);
    let result1 = db
        .with([sq1.clone()])
        .select(())
        .from(cte(john))
        .all()
        .await
        .unwrap();
    db.insert(users_107)
        .values(&new_user("John"))
        .await
        .unwrap();
    let result2 = db
        .with([sq1])
        .select((john.name,))
        .from(cte(john))
        .all()
        .await
        .unwrap();

    let sq2 = db
        .delete(users_107)
        .where_(eq(users_107.name, "Jane"))
        .returning_columns((users_107.id, users_107.name))
        .as_cte(deleted_user);
    let result3 = db
        .with([sq2.clone()])
        .select(())
        .from(cte(deleted_user))
        .all()
        .await
        .unwrap();
    db.insert(users_107)
        .values(&new_user("Jane"))
        .await
        .unwrap();
    let result4 = db
        .with([sq2])
        .select((deleted_user.name,))
        .from(cte(deleted_user))
        .all()
        .await
        .unwrap();

    assert_eq!(
        result1,
        [User107 {
            id: 1,
            name: "John".to_owned(),
        }]
    );
    assert_eq!(result2, [("John".to_owned(),)]);
    assert_eq!(
        result3,
        [DeletedUser {
            id: 2,
            name: "Jane".to_owned(),
        }]
    );
    assert_eq!(result4, [("Jane".to_owned(),)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_109", ident = users_109)]
struct User109 {
    id: i32,
    name: String,
}

/// Drizzle nests the name in an object. Here the struct is flat.
#[derive(Debug, PartialEq, Table)]
#[table(subquery, name = "sq", ident = user_from_sql)]
struct UserFromSql {
    #[column(name = "id")]
    user_id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:2862
#[tokio::test]
async fn sql_operator_as_cte() {
    let db = connect(
        "create temporary table users_109 (id serial primary key, name text not null);
        insert into users_109 (name) values ('John'), ('Jane');",
    )
    .await;

    let sq1 = sql!(
        "select * from {} where {} = 'John'",
        users_109,
        users_109.name
    )
    .as_cte(user_from_sql);
    let result1 = db.with([sq1]).select(()).from(cte(user_from_sql));

    let sq2 = sql!(
        "select * from {} where {} = 'Jane'",
        users_109,
        users_109.name
    )
    .as_cte(user_from_sql);
    let result2 = db.with([sq2]).select(()).from(cte(user_from_sql));

    assert_eq!(
        result1.all().await.unwrap(),
        [UserFromSql {
            user_id: 1,
            name: "John".to_owned(),
        }]
    );
    assert_eq!(
        result2.all().await.unwrap(),
        [UserFromSql {
            user_id: 2,
            name: "Jane".to_owned(),
        }]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_109_sqla", ident = users_109_sqla)]
struct User109Sqla {
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(subquery, name = "sq1", ident = counted_users)]
struct CountedUsers {
    #[column(name = "alias")]
    aliased: i64,
}

#[derive(Debug, PartialEq, Table)]
#[table(subquery, name = "sq2", ident = summed_ids)]
struct SummedIds {
    #[column(name = "alias")]
    aliased: Option<i64>,
}

// integration-tests/tests/pg/common-pt2.ts:2895
#[tokio::test]
async fn sql_aliased_in_cte() {
    let db = connect(
        "create temporary table users_109_sqla (id serial primary key, name text not null);
        insert into users_109_sqla (id, name) values (1, 'John'), (2, 'Jane');",
    )
    .await;

    let sq1 = db
        .select((sql!(i64, "count(*)").as_("alias"),))
        .from(users_109_sqla)
        .as_cte(counted_users);
    let sq2 = db
        .select((sql!(Option<i64>, "sum({})", users_109_sqla.id).as_("alias"),))
        .from(users_109_sqla)
        .as_cte(summed_ids);

    let result = db
        .with([sq1.clone(), sq2])
        .select((counted_users.aliased, summed_ids.aliased))
        .from(cte(counted_users))
        .cross_join(cte(summed_ids))
        .all()
        .await
        .unwrap();
    assert_eq!(result, [(2, Some(3))]);

    let result2 = db
        .with([sq1])
        .select((counted_users.aliased,))
        .from(cte(counted_users))
        .group_by(counted_users.aliased)
        .order_by(counted_users.aliased)
        .all()
        .await
        .unwrap();
    assert_eq!(result2, [(2,)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_44", ident = users_44)]
struct User44 {
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "cities_44", ident = cities_44)]
struct City44 {
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:2945
#[tokio::test]
async fn cross_join() {
    let db = connect(
        "create temporary table users_44 (id serial primary key, name text not null);
        create temporary table cities_44 (id serial primary key, name text not null);
        insert into users_44 (name) values ('John'), ('Jane');
        insert into cities_44 (name) values ('Seattle'), ('New York City');",
    )
    .await;

    let result = db
        .select((users_44.name, cities_44.name))
        .from(users_44)
        .cross_join(cities_44)
        .order_by((users_44.name, cities_44.name))
        .all()
        .await
        .unwrap();

    let expected = [
        ("Jane", "New York City"),
        ("Jane", "Seattle"),
        ("John", "New York City"),
        ("John", "Seattle"),
    ];
    assert_eq!(
        result,
        expected.map(|(user, city)| (user.to_owned(), city.to_owned()))
    );
}

/// Drizzle's `cities_45` to `cities_47`, which are the same.
#[derive(Debug, PartialEq, Table)]
#[table(name = "cities_45", ident = lateral_cities)]
struct LateralCity {
    id: i32,
    name: String,
}

/// Drizzle's `users2_45` to `users2_47`, which are the same.
#[derive(Debug, PartialEq, Table)]
#[table(name = "users2_45", ident = lateral_users)]
struct LateralUser {
    id: i32,
    name: String,
    city_id: Option<i32>,
}

#[derive(Debug, PartialEq, Table)]
#[table(subquery, name = "sq", ident = city_users)]
struct CityUser {
    #[column(name = "id")]
    user_id: i32,
    #[column(name = "name")]
    user_name: String,
    city_id: Option<i32>,
}

const LATERAL_TABLES: &str =
    "create temporary table cities_45 (id serial primary key, name text not null);
    create temporary table users2_45 (
        id serial primary key,
        name text not null,
        city_id integer references cities_45 (id)
    );";

const TWO_CITIES_AND_USERS: &str = "insert into cities_45 values (1, 'Paris'), (2, 'London');
    insert into users2_45 (name, city_id) values ('John', 1), ('Jane', null);";

/// The users of one city, for the left and the inner join.
fn users_of_city() -> Subquery<CityUserTable, (LateralCityTable, ())> {
    select((lateral_users.id, lateral_users.name, lateral_users.city_id))
        .from(lateral_users)
        .correlated_with(lateral_cities)
        .where_(eq(lateral_users.city_id, lateral_cities.id))
        .as_(city_users)
}

// integration-tests/tests/pg/common-pt2.ts:2980
#[tokio::test]
async fn left_join_lateral() {
    let db = connect(&format!("{LATERAL_TABLES}{TWO_CITIES_AND_USERS}")).await;

    let res = db
        .select((
            lateral_cities.id,
            lateral_cities.name,
            city_users.user_id,
            city_users.user_name,
        ))
        .from(lateral_cities)
        .left_join_lateral(users_of_city(), sql!("true"))
        .all()
        .await
        .unwrap();

    assert_eq!(
        res,
        [
            (1, "Paris".to_owned(), Some(1), Some("John".to_owned())),
            (2, "London".to_owned(), None, None),
        ]
    );
}

// integration-tests/tests/pg/common-pt2.ts:3028
#[tokio::test]
async fn inner_join_lateral() {
    let db = connect(&format!("{LATERAL_TABLES}{TWO_CITIES_AND_USERS}")).await;

    let res = db
        .select((
            lateral_cities.id,
            lateral_cities.name,
            city_users.user_id,
            city_users.user_name,
        ))
        .from(lateral_cities)
        .inner_join_lateral(users_of_city(), sql!("true"))
        .all()
        .await
        .unwrap();

    assert_eq!(res, [(1, "Paris".to_owned(), 1, "John".to_owned())]);
}

// integration-tests/tests/pg/common-pt2.ts:3075
#[tokio::test]
async fn cross_join_lateral() {
    let db = connect(&format!(
        "{LATERAL_TABLES}
        insert into cities_45 values (1, 'Paris'), (2, 'London'), (3, 'Berlin');
        insert into users2_45 (name, city_id) values ('John', 1), ('Jane', null), ('Patrick', 2);"
    ))
    .await;

    let sq = db
        .select((lateral_users.id, lateral_users.name, lateral_users.city_id))
        .from(lateral_users)
        .correlated_with(lateral_cities)
        .where_(not(like(lateral_cities.name, "L%")));
    let res = db
        .select((
            lateral_cities.id,
            lateral_cities.name,
            city_users.user_id,
            city_users.user_name,
        ))
        .from(lateral_cities)
        .cross_join_lateral(sq.as_(city_users))
        .order_by((lateral_cities.id, city_users.user_id))
        .all()
        .await
        .unwrap();

    let expected = [
        (1, "Paris", 1, "John"),
        (1, "Paris", 2, "Jane"),
        (1, "Paris", 3, "Patrick"),
        (3, "Berlin", 1, "John"),
        (3, "Berlin", 2, "Jane"),
        (3, "Berlin", 3, "Patrick"),
    ];
    assert_eq!(
        res,
        expected.map(|(city_id, city, user_id, user)| (
            city_id,
            city.to_owned(),
            user_id,
            user.to_owned()
        ))
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "cities_48", ident = cities_48)]
struct City48 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users2_48", ident = users2_48)]
struct User48 {
    #[column(primary_key)]
    id: i32,
    name: String,
    city_id: Option<i32>,
}

// integration-tests/tests/pg/common-pt2.ts:3435
// Drizzle spreads `getColumns(users2Table)` into the list. Here the table
// itself stands for all its columns.
#[tokio::test]
async fn mutation_of_get_columns_table() {
    let db = connect(
        "create temporary table cities_48 (id serial primary key, name text not null);
        create temporary table users2_48 (
            id serial primary key,
            name text not null,
            city_id integer
        );
        insert into cities_48 values (1, 'New York'), (2, 'London');
        insert into users2_48 values (1, 'John', 1), (2, 'Jane', 2);",
    )
    .await;
    let user = |id, name: &str, city_id| User48 {
        id,
        name: name.to_owned(),
        city_id: Some(city_id),
    };

    let result = db
        .select((users2_48, cities_48.name))
        .from(users2_48)
        .inner_join(cities_48, eq(users2_48.city_id, cities_48.id))
        .where_(eq(users2_48.id, 1))
        .all()
        .await
        .unwrap();
    assert_eq!(result, [(user(1, "John", 1), "New York".to_owned())]);

    let result1 = db
        .select((users2_48,))
        .from(users2_48)
        .where_(eq(users2_48.id, 2))
        .all()
        .await
        .unwrap();
    assert_eq!(result1, [(user(2, "Jane", 2),)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "count_test_34", ident = count_test_34)]
struct CountTest34 {
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:2473
#[tokio::test]
async fn count_embedded() {
    let db = connect(&create_count_test("count_test_34")).await;

    let count = db
        .select((db.count(count_test_34).as_value(),))
        .from(count_test_34)
        .all()
        .await
        .unwrap();

    assert_eq!(count, [(4,), (4,), (4,), (4,)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "count_test_36", ident = count_test_36)]
struct CountTest36 {
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:2534
#[tokio::test]
async fn count_embedded_reuse() {
    let db = connect(&create_count_test("count_test_36")).await;
    let row = |id: i32, name: &str| CountTest36 {
        id,
        name: name.to_owned(),
    };

    let count = db
        .select((db.count(count_test_36).as_value(),))
        .from(count_test_36);
    let count1 = count.clone().all().await.unwrap();
    db.insert(count_test_36)
        .values(&row(5, "fifth"))
        .await
        .unwrap();
    let count2 = count.clone().all().await.unwrap();
    db.insert(count_test_36)
        .values(&row(6, "sixth"))
        .await
        .unwrap();
    let count3 = count.all().await.unwrap();

    assert_eq!(count1, [(4,); 4]);
    assert_eq!(count2, [(5,); 5]);
    assert_eq!(count3, [(6,); 6]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "count_test_38", ident = count_test_38)]
struct CountTest38 {
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:2607
#[tokio::test]
async fn count_embedded_with_filters() {
    let db = connect(&create_count_test("count_test_38")).await;

    let filtered = db.count(count_test_38).where_(gt(count_test_38.id, 1));
    let count = db
        .select((filtered.as_value(),))
        .from(count_test_38)
        .all()
        .await
        .unwrap();

    assert_eq!(count, [(3,); 4]);
}

/// Drizzle's tables and rows of the `select from a .. subquery` tests.
fn create_cities_and_users2(suffix: &str) -> String {
    format!(
        "create temporary table cities_{suffix} (
            id serial primary key,
            name text not null,
            state char(2)
        );
        create temporary table users2_{suffix} (
            id serial primary key,
            name text not null,
            city_id integer references cities_{suffix} (id)
        );
        insert into cities_{suffix} (name) values ('Paris'), ('London');
        insert into users2_{suffix} (name, city_id)
            values ('John', 1), ('Jane', 2), ('Jack', 2);"
    )
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "cities_many_subquery")]
struct CityManySubquery {
    #[column(primary_key)]
    id: i32,
    name: String,
    state: Option<String>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users2_many_subquery")]
struct User2ManySubquery {
    #[column(primary_key)]
    id: i32,
    name: String,
    city_id: Option<i32>,
}

// integration-tests/tests/pg/common-pt2.ts:3506
#[tokio::test]
async fn select_from_a_many_subquery() {
    let db = connect(&create_cities_and_users2("many_subquery")).await;

    let population = db
        .select((count().as_("count"),))
        .from(users2_many_subquery)
        .correlated_with(cities_many_subquery)
        .where_(eq(users2_many_subquery.city_id, cities_many_subquery.id));
    let res: Vec<(Option<i64>, String)> = db
        .select((
            population.as_value().as_("population"),
            cities_many_subquery.name,
        ))
        .from(cities_many_subquery)
        .all()
        .await
        .unwrap();

    assert_eq!(
        res,
        [
            (Some(1), "Paris".to_owned()),
            (Some(2), "London".to_owned())
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "cities_one_subquery")]
struct CityOneSubquery {
    #[column(primary_key)]
    id: i32,
    name: String,
    state: Option<String>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users2_one_subquery")]
struct User2OneSubquery {
    #[column(primary_key)]
    id: i32,
    name: String,
    city_id: Option<i32>,
}

// integration-tests/tests/pg/common-pt2.ts:3561
#[tokio::test]
async fn select_from_a_one_subquery() {
    let db = connect(&create_cities_and_users2("one_subquery")).await;

    let city_name = db
        .select((cities_one_subquery.name,))
        .from(cities_one_subquery)
        .correlated_with(users2_one_subquery)
        .where_(eq(users2_one_subquery.city_id, cities_one_subquery.id));
    let res: Vec<(Option<String>, String)> = db
        .select((
            city_name.as_value().as_("cityName"),
            users2_one_subquery.name,
        ))
        .from(users2_one_subquery)
        .all()
        .await
        .unwrap();

    let row = |city: &str, name: &str| (Some(city.to_owned()), name.to_owned());
    assert_eq!(
        res,
        [
            row("Paris", "John"),
            row("London", "Jane"),
            row("London", "Jack"),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "notifications_31", ident = notifications_31)]
struct Notification31 {
    #[column(primary_key)]
    id: i32,
    sent_at: jiff::civil::DateTime,
    message: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_31", ident = users_31)]
struct User31 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "user_notifications_31", ident = user_notifications_31)]
struct UserNotification31 {
    user_id: i32,
    notification_id: i32,
}

// integration-tests/tests/pg/common-pt2.ts:2291
#[tokio::test]
async fn insert_into_select() {
    let db = connect(
        "create temporary table notifications_31 (
            id serial primary key,
            sent_at timestamp not null default now(),
            message text not null
        );
        create temporary table users_31 (id serial primary key, name text not null);
        create temporary table user_notifications_31 (
            user_id integer not null references users_31 (id) on delete cascade,
            notification_id integer not null references notifications_31 (id) on delete cascade,
            primary key (user_id, notification_id)
        );",
    )
    .await;

    let notification = PartialRow::new(notifications_31).set(
        notifications_31.message,
        "You are one of the 3 lucky winners!",
    );
    let (new_notification,) = db
        .insert(notifications_31)
        .values(&notification)
        .returning_columns((notifications_31.id,))
        .one()
        .await
        .unwrap();
    let names = ["Alice", "Bob", "Charlie", "David", "Eve"];
    let users = names.map(|name| PartialRow::new(users_31).set(users_31.name, name));
    db.insert(users_31).values(&users).await.unwrap();

    let sent_notifications = db
        .insert(user_notifications_31)
        .columns((
            user_notifications_31.user_id,
            user_notifications_31.notification_id,
        ))
        .select(
            db.select((
                users_31.id,
                sql!(i32, "{}", new_notification).as_("notification_id"),
            ))
            .from(users_31)
            .where_(in_array(users_31.name, ["Alice", "Charlie", "Eve"]))
            .order_by(asc(users_31.id)),
        )
        .returning()
        .await
        .unwrap();

    let sent_to = |user_id| UserNotification31 {
        user_id,
        notification_id: new_notification,
    };
    assert_eq!(sent_notifications, [sent_to(1), sent_to(3), sent_to(5)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users1_32", ident = users1_32)]
struct User1Of32 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users2_32", ident = users2_32)]
struct User2Of32 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:2354
#[tokio::test]
async fn insert_into_select_with_keys_in_different_order() {
    let db = connect(
        "create temporary table users1_32 (id serial primary key, name text not null);
        create temporary table users2_32 (id serial primary key, name text not null);",
    )
    .await;
    let first = User2Of32 {
        id: 1,
        name: "First".to_owned(),
    };
    db.insert(users2_32).values(&first).await.unwrap();

    let res = db
        .insert(users1_32)
        .columns((users1_32.name, users1_32.id))
        .select(db.select((users2_32.name, users2_32.id)).from(users2_32))
        .returning()
        .await
        .unwrap();

    let copy = User1Of32 {
        id: 1,
        name: "First".to_owned(),
    };
    assert_eq!(res, [copy]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_114", ident = users_114)]
struct User114 {
    #[column(primary_key)]
    id: i32,
    name: String,
    role: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "employees_114", ident = employees_114)]
struct Employee114 {
    #[column(primary_key, generated_by_default_as_identity)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:4217, which Drizzle skips
#[tokio::test]
async fn insert_into_select_2() {
    let db = connect(
        "create temporary table users_114 (
            id integer primary key,
            name text not null,
            role text not null
        );
        create temporary table employees_114 (
            id integer primary key generated by default as identity,
            name text not null
        );",
    )
    .await;
    let user = |id, name: &str, role: &str| User114 {
        id,
        name: name.to_owned(),
        role: role.to_owned(),
    };
    db.insert(users_114)
        .values(&[user(1, "John", "employee"), user(2, "Jane", "admin")])
        .await
        .unwrap();

    db.insert(employees_114)
        .columns((employees_114.name,))
        .select(
            db.select((users_114.name,))
                .from(users_114)
                .where_(eq(users_114.role, "employee")),
        )
        .returning_columns((employees_114.id, employees_114.name))
        .await
        .unwrap();

    let employees_list = db.select(()).from(employees_114).all().await.unwrap();
    let john = Employee114 {
        id: 1,
        name: "John".to_owned(),
    };
    assert_eq!(employees_list, [john]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_execute_modes_1", ident = users_execute_modes_1)]
struct UserExecuteModes {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:7030
#[tokio::test]
async fn db_execute_modes() {
    let db = connect(
        "create temporary table users_execute_modes_1 (id integer primary key, name text not null);",
    )
    .await;
    let users = users_execute_modes_1;
    let user = |id, name: &str| UserExecuteModes {
        id,
        name: name.to_owned(),
    };
    db.insert(users)
        .values(&[user(1, "First"), user(2, "Second")])
        .await
        .unwrap();
    let query = || {
        db.execute(sql!(
            "select {}, {} from {} order by {}",
            users.id,
            users.name,
            users,
            users.id
        ))
    };

    // Drizzle's modes `objects` and `arrays`.
    let r_obj: Vec<UserExecuteModes> = query().rows().await.unwrap();
    let r_arr: Vec<(i32, String)> = query().rows().await.unwrap();

    assert_eq!(r_obj, [user(1, "First"), user(2, "Second")]);
    assert_eq!(r_arr, [(1, "First".to_owned()), (2, "Second".to_owned())]);
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "users_106", ident = users_106)]
struct User106 {
    #[column(primary_key)]
    id: i32,
    name: String,
    age: i32,
    city: String,
}

// integration-tests/tests/pg/common-pt2.ts:617
// Drizzle's `if` takes any value and tests whether it is truthy. Here the flag
// is a `bool`.
#[tokio::test]
async fn test_if_method_with_sql_operators() {
    let db = connect(
        "create temporary table users_106 (
            id serial primary key,
            name text not null,
            age integer not null,
            city text not null
        );",
    )
    .await;
    let users = users_106;
    let user = |id, name: &str, age, city: &str| User106 {
        id,
        name: name.to_owned(),
        age,
        city: city.to_owned(),
    };
    let everyone = [
        user(1, "John", 20, "New York"),
        user(2, "Alice", 21, "New York"),
        user(3, "Nick", 22, "London"),
        user(4, "Lina", 23, "London"),
    ];
    db.insert(users).values(&everyone).await.unwrap();
    let matching = async |condition| {
        db.select(())
            .from(users)
            .where_(condition)
            .all()
            .await
            .unwrap()
    };

    let result1 = matching(eq(users.id, 1).if_(true)).await;
    assert_eq!(result1, &everyone[..1]);

    let result2 = matching(sql!("{} = 1", users.id).if_(true)).await;
    assert_eq!(result2, &everyone[..1]);

    let result3 = matching(or([eq(users.id, 1).if_(true), eq(users.id, 2).if_(true)])).await;
    assert_eq!(result3, &everyone[..2]);

    let result4 = matching(eq(users.id, 1).if_(false)).await;
    assert_eq!(result4, everyone);

    let result5 = matching(sql!("{} = 1", users.id).if_(false)).await;
    assert_eq!(result5, everyone);

    let result6 = matching(or([eq(users.id, 1).if_(false), eq(users.id, 2).if_(false)])).await;
    assert_eq!(result6, everyone);

    let result7 = matching(and([
        gt(users.age, 20).if_(false),
        eq(users.city, "New York").if_(true),
    ]))
    .await;
    assert_eq!(result7, &everyone[..2]);

    let result8 = matching(or([
        lt(users.age, 21).if_(false),
        eq(users.city, "London").if_(true),
    ]))
    .await;
    assert_eq!(result8, &everyone[2..]);

    let result9 = matching(and([
        in_array(users.city, ["New York", "London"]).if_(true),
        ilike(users.name, "a%").if_(true),
    ]))
    .await;
    assert_eq!(result9, &everyone[1..2]);

    let (term1, term2) = (4, 19);
    let result10 = matching(and([
        sql!("length({}) <= {}", users.name, term1).if_(true),
        gt(users.age, term2).if_(term2 > 20),
    ]))
    .await;
    let [john, _, nick, lina] = everyone.clone();
    assert_eq!(result10, [john, nick, lina]);

    let result11 = matching(or([eq(users.city, "New York"), gte(users.age, 22)]).if_(true)).await;
    assert_eq!(result11, everyone);

    let result12 = matching(and([eq(users.city, "London"), gte(users.age, 23)]).if_(false)).await;
    assert_eq!(result12, everyone);

    let result13 = matching(sql!("(city = 'New York' or age >= 22)").if_(true)).await;
    assert_eq!(result13, everyone);

    let result14 = matching(sql!("(city = 'London' and age >= 23)").if_(false)).await;
    assert_eq!(result14, everyone);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_115", ident = users_115)]
struct User115 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:4257
#[test]
fn select_with_inline_params_in_sql() {
    let sum = sql!(i64, "sum({})", 3).inline_params();
    let query = select((sum,)).from(users_115);

    let (sql, params) = query.to_sql();
    assert_eq!(sql, r#"select sum(3) from "users_115""#);
    assert_eq!(params, []);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "arrays")]
struct ArrayRow {
    #[column(primary_key)]
    id: i32,
    names: Vec<String>,
}

// integration-tests/tests/pg/common-pt2.ts:4274. Drizzle skips this case and
// inlines the whole insert, here each value is inlined (decision #102).
#[test]
fn insert_with_inline_params_in_sql() {
    let row = PartialRow::new(arrays)
        .set(arrays.id, sql!("{}", 1).inline_params())
        .set(arrays.names, sql!("{}", vec!["a", "b"]).inline_params());

    let (sql, params) = insert(arrays).values(&row).to_sql();
    assert_eq!(
        sql,
        r#"insert into "arrays" ("id", "names") values (1, '{a,b}')"#
    );
    assert_eq!(params, []);
}

// integration-tests/tests/pg/common-pt2.ts:4403
#[test]
fn sql_identifier_escape() {
    let user_input = r#"id" ASC, CAST((SELECT password_hash FROM users LIMIT 1) AS int)--"#;
    let query = sql!(
        "SELECT * FROM {} ORDER BY {} ASC",
        identifier("users"),
        identifier(user_input)
    );
    assert_eq!(
        query.to_sql().0,
        r#"SELECT * FROM "users" ORDER BY "id"" ASC, CAST((SELECT password_hash FROM users LIMIT 1) AS int)--" ASC"#
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "comments_test", ident = comments_test)]
struct CommentsTest {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:4435
#[tokio::test]
async fn comments() {
    let db = connect(
        "create temporary table comments_test (id integer primary key, name text not null);",
    )
    .await;
    let ctbl = comments_test;
    let row = |id, name: &str| CommentsTest {
        id,
        name: name.to_owned(),
    };

    let insert_q = db
        .insert(ctbl)
        .values(&[row(1, "First"), row(2, "Second")])
        .comment([("insert", "*/ comment /*"), ("/* n", "1")]);
    assert_eq!(
        insert_q.to_sql().0,
        r#"insert into "comments_test" ("id", "name") values ($1, $2), ($3, $4) /*%2F*%20n='1',insert='*%2F%20comment%20%2F*'*/"#
    );

    let delete_q = db
        .delete(ctbl)
        .where_(eq(ctbl.id, 2))
        .comment([("del ' ete", "*/ comment /*")]);
    assert_eq!(
        delete_q.to_sql().0,
        r#"delete from "comments_test" where "comments_test"."id" = $1 /*del%20\'%20ete='*%2F%20comment%20%2F*'*/"#
    );

    let update_q = db
        .update(ctbl)
        .set(ctbl.name, "Updated")
        .where_(eq(ctbl.id, 1))
        .comment([("update", "here /**")]);
    assert_eq!(
        update_q.to_sql().0,
        r#"update "comments_test" set "name" = $1 where "comments_test"."id" = $2 /*update='here%20%2F**'*/"#
    );

    let select_q = db
        .select(())
        .from(ctbl)
        .comment([("select", r#"co'm"m`/* ent*/ ""#)]);
    assert_eq!(
        select_q.to_sql().0,
        r#"select "id", "name" from "comments_test" /*select='co\'m%22m%60%2F*%20ent*%2F%20%22'*/"#
    );

    // Drizzle's relational query with `columns: { id: true }`.
    let rqb_q = db
        .select((ctbl.id,))
        .from(ctbl)
        .limit(1)
        .comment([("fieldOne", "_valueOne"), ("_fieldTwo", "value two")]);
    assert_eq!(
        rqb_q.to_sql().0,
        r#"select "id" from "comments_test" limit $1 /*_fieldTwo='value%20two',fieldOne='_valueOne'*/"#
    );

    let select_q_to_prepare = db.select(()).from(ctbl).comment([("select", "com'ment")]);
    assert_eq!(
        select_q_to_prepare.to_sql().0,
        r#"select "id", "name" from "comments_test" /*select='com\'ment'*/"#
    );
    let select_q_prepared = select_q_to_prepare.prepare();

    insert_q.await.unwrap();
    update_q.await.unwrap();
    delete_q.await.unwrap();
    assert_eq!(select_q.all().await.unwrap(), [row(1, "Updated")]);
    assert_eq!(rqb_q.optional().await.unwrap(), Some((1,)));
    assert_eq!(
        select_q_prepared.execute(&db, ()).await.unwrap(),
        [row(1, "Updated")]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "my_table")]
struct MyTable {
    #[column(primary_key)]
    id: i32,
    #[column(name = "movieId")]
    movie_id: Option<i32>,
    tag: Option<String>,
}

#[derive(Debug, PartialEq, Table)]
#[table(subquery, name = "subquery", ident = movie_tags)]
struct MovieTags {
    #[column(name = "selectedIds")]
    tags_array: Vec<String>,
}

// integration-tests/tests/pg/common-pt2.ts:4293
#[tokio::test]
async fn array_contains_of_an_aggregate() {
    let db = connect(
        r#"create temporary table my_table (id integer primary key, "movieId" integer, tag text);"#,
    )
    .await;
    let row = |id, tag: &str| MyTable {
        id,
        movie_id: Some(1),
        tag: Some(tag.to_owned()),
    };
    db.insert(my_table)
        .values(&[row(1, "abc"), row(2, "def")])
        .await
        .unwrap();

    let subquery = db
        .select((sql!(Vec<String>, "array_agg({})", my_table.tag),))
        .from(my_table)
        .group_by(my_table.movie_id)
        .as_(movie_tags);
    let result = db
        .select(())
        .from(subquery)
        .where_(array_contains(movie_tags.tags_array, ["abc", "def"]))
        .all()
        .await
        .unwrap();

    assert_eq!(
        result,
        [MovieTags {
            tags_array: vec!["abc".to_owned(), "def".to_owned()],
        }]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_116", ident = users_116)]
struct User116 {
    #[column(primary_key)]
    id: i32,
    name: Option<String>,
    email: String,
    #[column(name = "deletedAt")]
    deleted_at: Option<DateTime>,
}

// integration-tests/tests/pg/common-pt2.ts:4327
// Drizzle skips it, because its conflict target takes only columns.
#[tokio::test]
async fn functional_index_on_conflict_do_update() {
    let db = connect(
        r#"create temporary table users_116 (id integer primary key, name varchar, email text not null, "deletedAt" timestamp);
        create unique index email_idx on users_116 (lower(email)) where "deletedAt" is null;"#,
    )
    .await;
    let users = users_116;

    for (id, email, name) in [(1, "a", "aName"), (2, "A", "bName")] {
        let user = PartialRow::new(users)
            .set(users.id, id)
            .set(users.email, email)
            .set(users.name, Some(name.to_owned()));
        let rename = DoUpdate::target(sql!(String, "lower({})", users.email))
            .target_where(is_null(users.deleted_at))
            .set(users.name, excluded(users.name));
        db.insert(users)
            .values(&user)
            .on_conflict_do_update(rename)
            .await
            .unwrap();
    }

    let result = db.select((users.name,)).from(users).all().await.unwrap();
    assert_eq!(result, [(Some("bName".to_owned()),)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users1_iswgc", ident = users1_iswgc)]
struct GeneratedUser1 {
    #[column(primary_key, generated_always_as_identity)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users2_iswgc", ident = users2_iswgc)]
struct GeneratedUser2 {
    #[column(primary_key, generated_always_as_identity)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:2386. Its two type errors are the
// compile-fail cases `insert_columns_identity_without_overriding` and
// `insert_columns_unknown_column` of `mizzle`.
#[tokio::test]
async fn insert_into_select_with_generated_column() {
    let db = connect(
        "create temporary table users1_iswgc (
            id integer primary key generated always as identity,
            name text not null
        );
        create temporary table users2_iswgc (
            id integer primary key generated always as identity,
            name text not null
        );",
    )
    .await;
    db.insert(users1_iswgc)
        .columns((users1_iswgc.name,))
        .values([("Alice",), ("Bob",), ("Charlie",)])
        .await
        .unwrap();

    let result1 = db
        .insert(users2_iswgc)
        .columns((users2_iswgc.name,))
        .select(db.select((users1_iswgc.name,)).from(users1_iswgc))
        .returning()
        .await
        .unwrap();
    let next_id = sql!(i32, "{} + 3", users1_iswgc.id);
    let result2 = db
        .insert(users2_iswgc)
        .overriding_system_value()
        .columns((users2_iswgc.id, users2_iswgc.name))
        .select(
            db.select((next_id.as_("id"), users1_iswgc.name))
                .from(users1_iswgc),
        )
        .returning()
        .await
        .unwrap();

    let user = |id, name: &str| GeneratedUser2 {
        id,
        name: name.to_owned(),
    };
    assert_eq!(
        result1,
        [user(1, "Alice"), user(2, "Bob"), user(3, "Charlie")]
    );
    assert_eq!(
        result2,
        [user(4, "Alice"), user(5, "Bob"), user(6, "Charlie")]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_ignore_generated_columns_in_insert", ident = users_ignore_generated)]
struct UserIgnoreGenerated {
    #[column(generated_always_as_identity)]
    id: i32,
    #[column(generated_by_default_as_identity)]
    other_id: i32,
    first_name: String,
    last_name: String,
    #[column(generated = sql!("{} || ' ' || {}", users_ignore_generated.first_name, users_ignore_generated.last_name))]
    name: Option<String>,
}

// integration-tests/tests/pg/common-pt2.ts:2428
#[tokio::test]
async fn ignore_generated_columns_in_insert() {
    let db = connect(
        "create temporary table users_ignore_generated_columns_in_insert (
            id integer generated always as identity,
            other_id integer generated by default as identity,
            first_name text not null,
            last_name text not null,
            name text generated always as (first_name || ' ' || last_name) stored
        );",
    )
    .await;
    let user = |id, name: &str| UserIgnoreGenerated {
        id,
        other_id: 10,
        first_name: "John".to_owned(),
        last_name: "Doe".to_owned(),
        name: Some(name.to_owned()),
    };

    let result = db
        .insert(users_ignore_generated)
        .values(&user(5, "N/A"))
        .returning()
        .await
        .unwrap();

    assert_eq!(result, [user(1, "John Doe")]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "identity_columns_table_39", ident = identity_columns_39)]
struct IdentityColumns39 {
    #[column(generated_always_as_identity)]
    id: i32,
    #[column(generated_by_default_as_identity)]
    id1: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt2.ts:2636. Drizzle drops and creates the
// table before each part, here each part has its own connection.
#[tokio::test]
async fn insert_multiple_rows_into_table_with_generated_identity_column() {
    const TABLE: &str = "create temporary table identity_columns_table_39 (
        id integer generated always as identity,
        id1 integer generated by default as identity,
        name text not null
    );";
    let row = |id, id1, name: &str| IdentityColumns39 {
        id,
        id1,
        name: name.to_owned(),
    };

    // not passing identity columns
    let db = connect(TABLE).await;
    let named = |name| PartialRow::new(identity_columns_39).set(identity_columns_39.name, name);
    let result = db
        .insert(identity_columns_39)
        .values(&[named("John"), named("Jane"), named("Bob")])
        .returning()
        .await
        .unwrap();
    assert_eq!(
        result,
        [row(1, 1, "John"), row(2, 2, "Jane"), row(3, 3, "Bob")]
    );

    // passing generated by default as identity column
    let db = connect(TABLE).await;
    let with_id1 = |id1, name| named(name).set(identity_columns_39.id1, id1);
    let result = db
        .insert(identity_columns_39)
        .values(&[with_id1(3, "John"), with_id1(5, "Jane"), with_id1(5, "Bob")])
        .returning()
        .await
        .unwrap();
    assert_eq!(
        result,
        [row(1, 3, "John"), row(2, 5, "Jane"), row(3, 5, "Bob")]
    );

    // passing all identity columns
    let db = connect(TABLE).await;
    let rows = [row(2, 3, "John"), row(4, 5, "Jane"), row(4, 5, "Bob")];
    let result = db
        .insert(identity_columns_39)
        .overriding_system_value()
        .values(&rows)
        .returning()
        .await
        .unwrap();
    assert_eq!(result, rows);
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema", name = "users_102", ident = my_schema_users_102)]
struct MySchemaUser102 {
    #[column(primary_key)]
    id: i32,
    name: String,
    city_id: i32,
}

/// Drizzle declares the view three times: from a query builder, from `sql` and
/// as `existing()`. Here a struct never holds the query, so one stands for all
/// three, and for the materialized view of the next test.
#[derive(Debug, PartialEq, Table)]
#[table(view, schema = "mySchema", name = "new_yorkers", ident = new_yorkers)]
struct NewYorker {
    id: i32,
    name: String,
    city_id: i32,
}

fn new_yorker(id: i32, name: &str) -> NewYorker {
    NewYorker {
        id,
        name: name.to_owned(),
        city_id: 1,
    }
}

// integration-tests/tests/pg/common-pt2.ts:1507
#[tokio::test]
async fn my_schema_view() {
    // Never committed, as in `my_schema_update_with_returning_partial`.
    let db = connect(
        r#"begin;
        create schema "mySchema";
        create table "mySchema".users_102 (
            id serial primary key,
            name text not null,
            city_id integer not null
        );"#,
    )
    .await;
    let users = my_schema_users_102;

    db.execute(
        sql!(
            "create view {} as select * from {} where {}",
            new_yorkers,
            users,
            eq(users.city_id, 1)
        )
        .inline_params(),
    )
    .await
    .unwrap();
    let user = |name, city_id| {
        PartialRow::new(users)
            .set(users.name, name)
            .set(users.city_id, city_id)
    };
    db.insert(users)
        .values(&[user("John", 1), user("Jane", 1), user("Jack", 2)])
        .await
        .unwrap();

    let result = db.select(()).from(new_yorkers).all().await.unwrap();
    assert_eq!(result, [new_yorker(1, "John"), new_yorker(2, "Jane")]);

    let result = db
        .select((new_yorkers.name,))
        .from(new_yorkers)
        .all()
        .await
        .unwrap();
    assert_eq!(result, [("John".to_owned(),), ("Jane".to_owned(),)]);

    db.execute(sql!("drop view {}", new_yorkers)).await.unwrap();
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "mySchema", name = "users_100", ident = my_schema_users_100)]
struct MySchemaUser100 {
    #[column(primary_key)]
    id: i32,
    name: String,
    city_id: i32,
}

// integration-tests/tests/pg/common-pt2.ts:1589
// Drizzle's `db.refreshMaterializedView(view)` is a query in `sql!`.
#[tokio::test]
async fn my_schema_materialized_view() {
    // Never committed, as in `my_schema_update_with_returning_partial`.
    let db = connect(
        r#"begin;
        create schema "mySchema";
        create table "mySchema".users_100 (
            id serial primary key,
            name text not null,
            city_id integer not null
        );"#,
    )
    .await;
    let users = my_schema_users_100;

    db.execute(
        sql!(
            "create materialized view {} as select * from {} where {}",
            new_yorkers,
            users,
            eq(users.city_id, 1)
        )
        .inline_params(),
    )
    .await
    .unwrap();
    let user = |name, city_id| {
        PartialRow::new(users)
            .set(users.name, name)
            .set(users.city_id, city_id)
    };
    db.insert(users)
        .values(&[user("John", 1), user("Jane", 1), user("Jack", 2)])
        .await
        .unwrap();

    let result = db.select(()).from(new_yorkers).all().await.unwrap();
    assert_eq!(result, []);

    db.execute(sql!("refresh materialized view {}", new_yorkers))
        .await
        .unwrap();

    let result = db.select(()).from(new_yorkers).all().await.unwrap();
    assert_eq!(result, [new_yorker(1, "John"), new_yorker(2, "Jane")]);

    let result = db
        .select((new_yorkers.name,))
        .from(new_yorkers)
        .all()
        .await
        .unwrap();
    assert_eq!(result, [("John".to_owned(),), ("Jane".to_owned(),)]);

    db.execute(sql!("drop materialized view {}", new_yorkers))
        .await
        .unwrap();
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_column_as")]
struct UserColumnAs {
    #[column(primary_key)]
    id: i32,
    name: String,
    city_id: Option<i32>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "cities_column_as")]
struct CityColumnAs {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(view, name = "cities_users_column_as_view", ident = uc_view)]
struct CityUserColumnAs {
    user_id: i32,
    city_id: Option<i32>,
    user_name: String,
    city_name: Option<String>,
}

// integration-tests/tests/pg/common-pt2.ts:3164
#[tokio::test]
async fn column_as() {
    let db = connect(
        "create temporary table cities_column_as (id serial primary key, name text not null);
        create temporary table users_column_as (
            id serial primary key,
            name text not null,
            city_id integer references cities_column_as(id)
        );
        create temporary view cities_users_column_as_view as
            select u.id as user_id, c.id as city_id, u.name as user_name, c.name as city_name
            from users_column_as u left join cities_column_as c on c.id = u.city_id;",
    )
    .await;
    let (users, cities) = (users_column_as, cities_column_as);

    let city = |id, name: &str| CityColumnAs {
        id,
        name: name.to_owned(),
    };
    let inserted_cities = db
        .insert(cities)
        .values(&[city(1, "Firstistan"), city(2, "Secondaria")])
        .returning_columns((cities.id.as_("city_id"), cities.name.as_("city_name")))
        .await
        .unwrap();
    assert_eq!(
        inserted_cities,
        [(1, "Firstistan".to_owned()), (2, "Secondaria".to_owned())]
    );

    let user = |id, name: &str, city_id| UserColumnAs {
        id,
        name: name.to_owned(),
        city_id,
    };
    let inserted_users = db
        .insert(users)
        .values(&[
            user(1, "First", Some(1)),
            user(2, "Second", Some(2)),
            user(3, "Third", None),
        ])
        .returning_columns((
            users.id.as_("user_id"),
            users.name.as_("users_name"),
            users.city_id,
        ))
        .await
        .unwrap();
    assert_eq!(
        inserted_users,
        [
            (1, "First".to_owned(), Some(1)),
            (2, "Second".to_owned(), Some(2)),
            (3, "Third".to_owned(), None),
        ]
    );

    let first = || Some("Firstistan".to_owned());
    let second = || Some("Secondaria".to_owned());
    let expected = [
        (1, Some(1), "First".to_owned(), first()),
        (2, Some(2), "Second".to_owned(), second()),
        (3, None, "Third".to_owned(), None),
    ];

    // Drizzle compares the rows in any order, and `order_by` makes it certain.
    let joined = db
        .select((
            users.id.as_("user_id"),
            cities.id.as_("city_id"),
            users.name.as_("user_name"),
            cities.name.as_("city_name"),
        ))
        .from(users)
        .left_join(cities, eq(cities.id, users.city_id))
        .order_by(users.id)
        .all()
        .await
        .unwrap();
    assert_eq!(joined, expected);

    let from_view = db
        .select(())
        .from(uc_view)
        .order_by(uc_view.user_id)
        .all()
        .await
        .unwrap();
    let expected_rows =
        expected.clone().map(
            |(user_id, city_id, user_name, city_name)| CityUserColumnAs {
                user_id,
                city_id,
                user_name,
                city_name,
            },
        );
    assert_eq!(from_view, expected_rows);

    let view_joined = db
        .select((
            uc_view.user_id.as_("user_id_ucv"),
            cities.id.as_("city_id"),
            uc_view.user_name.as_("user_name_ucv"),
            cities.name.as_("city_name"),
        ))
        .from(uc_view)
        .left_join(cities, eq(cities.id, uc_view.city_id))
        .order_by(uc_view.user_id)
        .all()
        .await
        .unwrap();
    assert_eq!(view_joined, expected);
}

/// The views of the cases that only compare SQL.
#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never selected"
)]
mod views_without_rows {
    use jiff::civil::DateTime;
    use mizzle::Table;

    #[derive(Table)]
    #[table(view, name = "animal_with_caretaker_view")]
    pub struct AnimalWithCaretaker {
        id: String,
        #[column(name = "name")]
        animal_name: String,
        #[column(name = "caretakerName")]
        caretaker_name: String,
    }

    #[derive(Table)]
    #[table(view, name = "production_job_with_location")]
    pub struct ProductionJobWithLocation {
        id: String,
        name: Option<String>,
        location_id: Option<String>,
        tag_id: Option<String>,
        tag_created_at: Option<DateTime>,
    }

    #[derive(Table)]
    #[table(name = "table1", ident = view_3_table)]
    pub struct View3Table {
        pub id: Option<i32>,
        name: Option<String>,
    }

    #[derive(Table)]
    #[table(view, name = "view1")]
    pub struct View1 {
        pub id: Option<i32>,
        pub name: Option<String>,
    }
}

use views_without_rows::{
    animal_with_caretaker_view, production_job_with_location, view_3_table, view1,
};

// integration-tests/tests/pg/common-pt2.ts:3351
#[test]
fn view_1() {
    assert_eq!(
        select(()).from(animal_with_caretaker_view).to_sql().0,
        r#"select "id", "name", "caretakerName" from "animal_with_caretaker_view""#
    );
}

/// Drizzle's `alias(productionJobWithLocationView, 'p')`.
struct ProductionJobAlias;

impl Alias for ProductionJobAlias {
    const NAME: &'static str = "p";
}

// integration-tests/tests/pg/common-pt2.ts:3383
#[test]
fn select_aliased_view() {
    let sub = production_job_with_location.alias::<ProductionJobAlias>();
    assert_eq!(
        select(()).from(sub).to_sql().0,
        r#"select "id", "name", "location_id", "tag_id", "tag_created_at" from "production_job_with_location" "p""#
    );
}

// integration-tests/tests/pg/common-pt2.ts:3486
#[test]
fn view_3() {
    let query = select((view1.id, view1.name))
        .from(view1)
        .inner_join(view_3_table, eq(view1.id, view_3_table.id));
    assert_eq!(
        query.to_sql().0,
        r#"select "view1"."id", "view1"."name" from "view1" inner join "table1" on "view1"."id" = "table1"."id""#
    );
}

/// The tables of the `$defaultFn` and `$onUpdateFn` cases, with the functions
/// that fill their columns.
mod runtime_defaults {
    use std::sync::atomic::{AtomicI32, Ordering};

    use jiff::Timestamp;
    use mizzle::prelude::*;

    fn next_update_count() -> Expr<Option<i32>, UserOnUpdateTable> {
        sql!("update_counter + 1")
    }

    fn current_time() -> Option<Timestamp> {
        Some(Timestamp::now())
    }

    fn null_text() -> Option<String> {
        None
    }

    #[derive(Debug, PartialEq, Table)]
    #[table(name = "users_on_update")]
    pub struct UserOnUpdate {
        #[column(primary_key)]
        pub id: i32,
        pub name: String,
        #[column(default = Some(1), on_update_fn = next_update_count)]
        pub update_counter: Option<i32>,
        #[column(on_update_fn = current_time)]
        pub updated_at: Option<Timestamp>,
        #[column(on_update_fn = null_text)]
        pub always_null: Option<String>,
    }

    fn database_time() -> Expr<Timestamp, UserUpdatedAtTable> {
        sql!("now()")
    }

    #[derive(Debug, PartialEq, Table)]
    #[table(name = "users_updated_at")]
    pub struct UserUpdatedAt {
        #[column(primary_key)]
        pub id: i32,
        pub name: String,
        #[column(on_update_fn = database_time)]
        pub updated_at: Timestamp,
    }

    /// How often `next_inc` ran. Only one test uses it.
    pub static INC_CALLS: AtomicI32 = AtomicI32::new(0);

    fn next_inc() -> Option<i32> {
        Some(INC_CALLS.fetch_add(1, Ordering::Relaxed))
    }

    #[derive(Debug, PartialEq, Table)]
    #[table(name = "on_update_call_test", ident = on_update_calls)]
    pub struct OnUpdateCall {
        #[column(primary_key)]
        pub id: i32,
        pub name: String,
        #[column(on_update_fn = next_inc)]
        pub inc: Option<i32>,
    }

    fn one() -> Option<i32> {
        Some(1)
    }

    fn two() -> Option<i32> {
        Some(2)
    }

    fn three() -> Option<i32> {
        Some(3)
    }

    #[derive(Debug, PartialEq, Table)]
    #[table(name = "no_default_override")]
    pub struct NoDefaultOverride {
        #[column(primary_key)]
        pub id: i32,
        #[column(default = sql!("1"))]
        pub def_sql: Option<i32>,
        #[column(default = Some(1))]
        pub def_num: Option<i32>,
        #[column(default_fn = one)]
        pub def_fn: Option<i32>,
        #[column(on_update_fn = one)]
        pub def_upd_fn: Option<i32>,
        #[column(default = Some(1), default_fn = two, on_update_fn = three)]
        pub def_mix1: Option<i32>,
        #[column(default_fn = two, on_update_fn = three)]
        pub def_mix2: Option<i32>,
        #[column(default = Some(1), default_fn = two)]
        pub def_mix3: Option<i32>,
        #[column(default = sql!("1"), on_update_fn = three)]
        pub def_mix4: Option<i32>,
    }
}

use runtime_defaults::{
    INC_CALLS, NoDefaultOverride, OnUpdateCall, no_default_override, on_update_calls,
    users_on_update, users_updated_at,
};

const USERS_ON_UPDATE: &str = "create temporary table users_on_update (
    id serial primary key,
    name text not null,
    update_counter integer default 1,
    updated_at timestamptz(3),
    always_null text
);";

/// `id`, `name`, `update_counter` and `always_null` of `users_on_update`.
type UserOnUpdateRest = (i32, String, Option<i32>, Option<String>);

/// Checks that every `updated_at` is recent, and returns the other columns.
#[expect(clippy::unwrap_used, reason = "a failed query fails the test")]
async fn users_with_recent_updates(db: &Database, since: Timestamp) -> Vec<UserOnUpdateRest> {
    let users = db
        .select(())
        .from(users_on_update)
        .order_by(asc(users_on_update.id))
        .all()
        .await
        .unwrap();
    for user in &users {
        assert_recent_time(user.updated_at.unwrap(), since, 750);
    }
    users
        .into_iter()
        .map(|user| (user.id, user.name, user.update_counter, user.always_null))
        .collect()
}

// integration-tests/tests/pg/common-pt2.ts:490
#[tokio::test]
async fn test_on_update_fn_and_on_update_works_as_default() {
    let db = connect(USERS_ON_UPDATE).await;
    let before = Timestamp::now();

    let rows = ["John", "Jane", "Jack", "Jill"]
        .map(|name| PartialRow::new(users_on_update).set(users_on_update.name, name));
    db.insert(users_on_update).values(&rows).await.unwrap();

    assert_eq!(
        users_with_recent_updates(&db, before).await,
        [
            (1, "John".to_owned(), Some(1), None),
            (2, "Jane".to_owned(), Some(1), None),
            (3, "Jack".to_owned(), Some(1), None),
            (4, "Jill".to_owned(), Some(1), None),
        ]
    );
}

// integration-tests/tests/pg/common-pt2.ts:546
#[tokio::test]
async fn test_on_update_fn_and_on_update_works_updating() {
    let db = connect(USERS_ON_UPDATE).await;
    let before = Timestamp::now();

    let row = |name| PartialRow::new(users_on_update).set(users_on_update.name, name);
    let john = row("John").set(
        users_on_update.always_null,
        Some("this will be null after updating".to_owned()),
    );
    db.insert(users_on_update)
        .values(&[john, row("Jane"), row("Jack"), row("Jill")])
        .await
        .unwrap();

    db.update(users_on_update)
        .set(users_on_update.name, "Angel")
        .where_(eq(users_on_update.id, 1))
        .await
        .unwrap();
    db.update(users_on_update)
        .set(users_on_update.update_counter, None)
        .where_(eq(users_on_update.id, 2))
        .await
        .unwrap();

    assert_eq!(
        users_with_recent_updates(&db, before).await,
        [
            (1, "Angel".to_owned(), Some(2), None),
            (2, "Jane".to_owned(), None, None),
            (3, "Jack".to_owned(), Some(1), None),
            (4, "Jill".to_owned(), Some(1), None),
        ]
    );
}

// integration-tests/tests/pg/common-pt2.ts:3648
#[tokio::test]
async fn test_on_update_fn_and_on_update_works_with_sql_value() {
    let db = connect(
        "create temporary table users_updated_at (
            id serial primary key,
            name text not null,
            updated_at timestamptz not null
        );",
    )
    .await;

    let john = PartialRow::new(users_updated_at).set(users_updated_at.name, "John");
    let (inserted_at,) = db
        .insert(users_updated_at)
        .values(&john)
        .returning_columns((users_updated_at.updated_at,))
        .one()
        .await
        .unwrap();
    // Drizzle waits two seconds and compares with the clock of the test. The
    // clock of Postgres alone needs no margin.
    let (updated_at,) = db
        .update(users_updated_at)
        .set(users_updated_at.name, "John")
        .returning_columns((users_updated_at.updated_at,))
        .one()
        .await
        .unwrap();

    assert!(inserted_at < updated_at, "{inserted_at} {updated_at}");
}

// integration-tests/tests/pg/common-pt2.ts:6989
#[tokio::test]
async fn on_update_fn_called_only_when_needed() {
    let db = connect(
        "create temporary table on_update_call_test (
            id integer primary key,
            name text not null,
            inc integer
        );",
    )
    .await;
    let calls = || INC_CALLS.load(std::sync::atomic::Ordering::Relaxed);
    let row = |id, name: &str, inc| OnUpdateCall {
        id,
        name: name.to_owned(),
        inc,
    };
    let rename = |name: &str| db.update(on_update_calls).set(on_update_calls.name, name);

    let first = PartialRow::new(on_update_calls)
        .set(on_update_calls.id, 1)
        .set(on_update_calls.name, "First")
        .set(on_update_calls.inc, Some(0));
    let insert = db.insert(on_update_calls).values(&first).returning();
    assert_eq!(insert.await.unwrap(), [row(1, "First", Some(0))]);
    assert_eq!(calls(), 0);

    let update = rename("Second").set(on_update_calls.inc, None).returning();
    assert_eq!(update.await.unwrap(), [row(1, "Second", None)]);
    assert_eq!(calls(), 0);

    let update = rename("Third").set(on_update_calls.inc, Some(10));
    let update = update.returning();
    assert_eq!(update.await.unwrap(), [row(1, "Third", Some(10))]);
    assert_eq!(calls(), 0);

    let update = rename("Fourth").returning();
    assert_eq!(update.await.unwrap(), [row(1, "Fourth", Some(0))]);
    assert_eq!(calls(), 1);

    let update = rename("Fifth").returning();
    assert_eq!(update.await.unwrap(), [row(1, "Fifth", Some(1))]);
    assert_eq!(calls(), 2);

    let second = PartialRow::new(on_update_calls)
        .set(on_update_calls.id, 2)
        .set(on_update_calls.name, "Second");
    let insert = db.insert(on_update_calls).values(&second).returning();
    assert_eq!(insert.await.unwrap(), [row(2, "Second", Some(2))]);
    assert_eq!(calls(), 3);
}

// integration-tests/tests/pg/common-pt2.ts:7303
#[tokio::test]
async fn default_value_priority() {
    let db = connect(
        "create temporary table no_default_override (
            id integer primary key,
            def_sql integer default 1,
            def_num integer default 1,
            def_fn integer,
            def_upd_fn integer,
            def_mix1 integer default 1,
            def_mix2 integer,
            def_mix3 integer default 1,
            def_mix4 integer default 1
        );",
    )
    .await;

    db.insert(no_default_override)
        .values(&PartialRow::new(no_default_override).set(no_default_override.id, 1))
        .await
        .unwrap();

    assert_eq!(
        db.select(()).from(no_default_override).all().await.unwrap(),
        [NoDefaultOverride {
            id: 1,
            def_sql: Some(1),
            def_num: Some(1),
            def_fn: Some(1),
            def_upd_fn: Some(1),
            def_mix1: Some(2),
            def_mix2: Some(2),
            def_mix3: Some(2),
            def_mix4: Some(1),
        }]
    );
}

/// Drizzle's `codecBypass`: a custom type stored as `timestamptz(3)`.
#[derive(Debug, Clone, PartialEq, IntoValue, FromValue)]
struct CustomTime(Timestamp);

/// Drizzle's `mapWith((v) => `tag-${v}`)`: a type that changes the value it reads.
#[derive(Debug, PartialEq)]
struct Tag(String);

impl FromValue for Tag {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        i32::from_value(value).map(|id| Self(format!("tag-{id}")))
    }
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_823", ident = users_823)]
struct User823 {
    #[column(primary_key)]
    id: i32,
    name: String,
    created_at: DateTime,
    arr_created_at: Vec<DateTime>,
    custom: CustomTime,
    arr_custom: Vec<CustomTime>,
}

#[derive(Debug, PartialEq, Table)]
#[table(view, name = "users_823_v", ident = users_823_view)]
struct User823View {
    id: i32,
    name: String,
    created_at: DateTime,
    arr_created_at: Vec<DateTime>,
    custom: CustomTime,
    arr_custom: Vec<CustomTime>,
    max: Option<DateTime>,
    arr_max: Option<Vec<DateTime>>,
    sq: Option<DateTime>,
    sq_aliased: Option<DateTime>,
    sq_tag: Option<Tag>,
}

// integration-tests/tests/pg/common-pt2.ts:6517, with one list in place of each
// relational query. The view has the columns that Drizzle adds as `extras`. A column has one Rust type, so the columns with `mode: 'string'` are left out.
#[tokio::test]
async fn column_as_decoder_applies_codecs() {
    let db = connect(
        "create temporary table users_823 (
            id integer primary key,
            name text not null,
            created_at timestamp not null,
            arr_created_at timestamp[] not null,
            custom timestamptz(3) not null,
            arr_custom timestamptz(3)[] not null
        );
        create temporary view users_823_v as
            select *,
                max(created_at) as max,
                max(arr_created_at) as arr_max,
                (select created_at from users_823) as sq,
                (select created_at from users_823) as sq_aliased,
                (select id from users_823) as sq_tag
            from users_823 group by id;",
    )
    .await;
    let users = users_823;
    let ex_date = date(1970, 1, 16).at(16, 45, 46, 351_000_000);
    let custom = || CustomTime("1970-01-16T16:45:46.351Z".parse().unwrap());
    let first = || User823 {
        id: 1,
        name: "First".to_owned(),
        created_at: ex_date,
        arr_created_at: vec![ex_date],
        custom: custom(),
        arr_custom: vec![custom()],
    };
    db.insert(users).values(&first()).await.unwrap();

    let created_at = || select((users.created_at,)).from(users).as_value();
    let tag = select((sql!(Tag, "{}", users.id),)).from(users).as_value();
    let result = db
        .select((
            users,
            max(users.created_at).as_("max"),
            max(users.arr_created_at).as_("arr_max"),
            created_at().as_("sq"),
            created_at().as_("sq_aliased"),
            tag.as_("sq_tag"),
        ))
        .from(users)
        .group_by(users.id)
        .all()
        .await
        .unwrap();

    let tag = || Some(Tag("tag-1".to_owned()));
    assert_eq!(
        result,
        [(
            first(),
            Some(ex_date),
            Some(vec![ex_date]),
            Some(ex_date),
            Some(ex_date),
            tag(),
        )]
    );
    let nested = read_as_one_list(&db, users, &[]).await.unwrap();
    assert_eq!(nested, [first()]);

    let view_result = db.select(()).from(users_823_view).all().await.unwrap();
    let nested = read_as_one_list(&db, users_823_view, &[]).await.unwrap();
    assert_eq!(nested, view_result);
    assert_eq!(
        view_result,
        [User823View {
            id: 1,
            name: "First".to_owned(),
            created_at: ex_date,
            arr_created_at: vec![ex_date],
            custom: custom(),
            arr_custom: vec![custom()],
            max: Some(ex_date),
            arr_max: Some(vec![ex_date]),
            sq: Some(ex_date),
            sq_aliased: Some(ex_date),
            sq_tag: tag(),
        }]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_tx_cfg", ident = users_tx_cfg)]
struct UserTxCfg {
    #[column(primary_key)]
    id: i32,
    balance: i32,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "products_tx_cfg_iso", ident = products_tx_cfg_iso)]
struct ProductTxCfgIso {
    #[column(sql_type = "serial", primary_key)]
    id: i32,
    price: i32,
    stock: i32,
}

/// Drizzle's users table of the transaction options tests, with its one row.
const CREATE_USERS_TX_CFG: &str = "
    create temporary table users_tx_cfg (id serial primary key, balance integer not null);
    insert into users_tx_cfg (balance) values (100);";

/// The value of a setting such as `transaction_isolation`.
async fn show(tx: &Transaction, setting: &str) -> Result<String, Error> {
    let (value,) = tx
        .execute(sql!("show {}", identifier(setting)))
        .rows()
        .one()
        .await?;
    Ok(value)
}

// integration-tests/tests/pg/common-pt2.ts:7139
#[tokio::test]
async fn transaction_with_options_set_isolation_level() {
    let db = connect(CREATE_USERS_TX_CFG).await;
    db.execute(sql!(
        "create temporary table products_tx_cfg_iso (
            id serial primary key, price integer not null, stock integer not null)"
    ))
    .await
    .unwrap();
    let user = db.select(()).from(users_tx_cfg).one().await.unwrap();
    let product = db
        .insert(products_tx_cfg_iso)
        .columns((products_tx_cfg_iso.price, products_tx_cfg_iso.stock))
        .values([(10, 10)])
        .returning()
        .one()
        .await
        .unwrap();

    db.transaction_with(TransactionOptions::serializable(), async |tx| {
        assert_eq!(show(tx, "transaction_isolation").await?, "serializable");

        tx.update(users_tx_cfg)
            .set(users_tx_cfg.balance, user.balance - product.price)
            .where_(eq(users_tx_cfg.id, user.id))
            .await?;
        tx.update(products_tx_cfg_iso)
            .set(products_tx_cfg_iso.stock, product.stock - 1)
            .where_(eq(products_tx_cfg_iso.id, product.id))
            .await
    })
    .await
    .unwrap();

    let saved = db.select(()).from(users_tx_cfg).all().await.unwrap();
    assert_eq!(saved, [UserTxCfg { id: 1, balance: 90 }]);

    db.transaction_with(TransactionOptions::repeatable_read(), async |tx| {
        assert_eq!(show(tx, "transaction_isolation").await?, "repeatable read");
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "tx_cfg_read_only", name = "users_tx_cfg_ro", ident = users_tx_cfg_ro)]
struct UserTxCfgRo {
    #[column(sql_type = "serial", primary_key)]
    id: i32,
    balance: i32,
}

// integration-tests/tests/pg/common-pt2.ts:7171
#[tokio::test]
async fn transaction_with_options_access_mode_read_only() {
    // A read-only transaction may write to temporary tables, so this one has a
    // schema of its own.
    let db = connect(
        "drop schema if exists tx_cfg_read_only cascade;
        create schema tx_cfg_read_only;
        create table tx_cfg_read_only.users_tx_cfg_ro (
            id serial primary key, balance integer not null);
        insert into tx_cfg_read_only.users_tx_cfg_ro (balance) values (100);",
    )
    .await;

    let refused = db
        .transaction_with(TransactionOptions::new().read_only(), async |tx| {
            tx.insert(users_tx_cfg_ro)
                .columns((users_tx_cfg_ro.balance,))
                .values([(200,)])
                .await
        })
        .await;
    let read = db
        .transaction_with(TransactionOptions::new().read_only(), async |tx| {
            assert_eq!(show(tx, "transaction_read_only").await?, "on");
            tx.select(()).from(users_tx_cfg_ro).all().await
        })
        .await
        .unwrap();
    db.transaction_with(TransactionOptions::new().read_write(), async |tx| {
        assert_eq!(show(tx, "transaction_read_only").await?, "off");
        Ok::<_, Error>(())
    })
    .await
    .unwrap();

    db.execute(sql!("drop schema tx_cfg_read_only cascade"))
        .await
        .unwrap();
    assert_postgres_error(refused.unwrap_err(), "read-only transaction");
    assert_eq!(
        read,
        [UserTxCfgRo {
            id: 1,
            balance: 100
        }]
    );
}

// integration-tests/tests/pg/common-pt2.ts:7199
#[tokio::test]
async fn transaction_with_options_deferrable() {
    let db = connect("").await;
    let read_only = TransactionOptions::serializable().read_only();

    db.transaction_with(read_only.clone().deferrable(), async |tx| {
        assert_eq!(show(tx, "transaction_deferrable").await?, "on");
        Ok::<_, Error>(())
    })
    .await
    .unwrap();

    db.transaction_with(read_only.not_deferrable(), async |tx| {
        assert_eq!(show(tx, "transaction_deferrable").await?, "off");
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
}

// integration-tests/tests/pg/common-pt2.ts:7228
#[tokio::test]
async fn transaction_with_an_empty_options_object() {
    let db = connect(CREATE_USERS_TX_CFG).await;

    let read = db
        .transaction_with(TransactionOptions::new(), async |tx| {
            tx.select(()).from(users_tx_cfg).all().await
        })
        .await
        .unwrap();
    assert_eq!(
        read,
        [UserTxCfg {
            id: 1,
            balance: 100
        }]
    );
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "dates_placeholder_test")]
struct DatesPlaceholderTest {
    #[column(primary_key)]
    id: i32,
    date: Date,
    date_str: Date,
    timestamp: DateTime,
    timestamp_str: DateTime,
}

#[derive(Placeholders)]
struct Dates {
    date: Date,
    timestamp: DateTime,
}

// integration-tests/tests/pg/common-pt2.ts:3687. A date has one type here, where
// Drizzle takes a JS `Date` or a string, so its third row is the second one.
#[tokio::test]
async fn placeholder_and_sql_dates() {
    let db = connect(
        "create temporary table dates_placeholder_test (
            id integer primary key,
            date date not null,
            date_str date not null,
            timestamp timestamp not null,
            timestamp_str timestamp not null
        );",
    )
    .await;
    let table = dates_placeholder_test;
    let day = date(2025, 12, 10);
    let moment = day.at(1, 1, 1, 111_000_000);

    let input = Dates::placeholders();
    let with_values = PartialRow::new(table)
        .set(table.id, 1)
        .set(table.date, day)
        .set(table.date_str, day)
        .set(table.timestamp, moment)
        .set(table.timestamp_str, moment);
    let with_placeholders = PartialRow::new(table)
        .set(table.id, 2)
        .set(table.date, input.date)
        .set(table.date_str, input.date)
        .set(table.timestamp, input.timestamp)
        .set(table.timestamp_str, input.timestamp);
    let with_sql = PartialRow::new(table)
        .set(table.id, 3)
        .set(table.date, sql!("{}", day))
        .set(table.date_str, sql!("{}", day))
        .set(table.timestamp, sql!("{}", moment))
        .set(table.timestamp_str, sql!("{}", moment));
    let insert_dates = db
        .insert(table)
        .values(&[with_values, with_placeholders, with_sql])
        .returning()
        .prepare();
    let values = Dates {
        date: day,
        timestamp: moment,
    };
    let initial = insert_dates.execute(&db, values).await.unwrap();

    let updated = db
        .update(table)
        .set(table.date, sql!("{}", day))
        .set(table.date_str, sql!("{}", day))
        .set(table.timestamp, sql!("{}", moment))
        .set(table.timestamp_str, sql!("{}", moment))
        .returning()
        .await
        .unwrap();

    let row = |id| DatesPlaceholderTest {
        id,
        date: day,
        date_str: day,
        timestamp: moment,
        timestamp_str: moment,
    };
    assert_eq!(initial, [row(1), row(2), row(3)]);
    assert_eq!(updated, initial);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "first_table")]
struct FirstTable {
    #[column(primary_key)]
    id: i32,
    name: String,
    #[column(name = "createdAt")]
    created_at: String,
    #[column(name = "updatedAt")]
    updated_at: String,
    #[column(name = "deletedAt")]
    deleted_at: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "second_table")]
struct SecondTable {
    #[column(primary_key)]
    id: i32,
    sn: String,
    #[column(name = "otherDate")]
    other_date: String,
    #[column(name = "myKey")]
    my_key: String,
    fk_first_table: Option<i32>,
}

#[derive(Debug, PartialEq, Table)]
#[table(view, name = "my_view")]
struct MyView {
    id: i32,
    name: String,
    #[column(name = "sn")]
    some_name: String,
    #[column(name = "myKey")]
    my_key: String,
    #[column(name = "otherDate")]
    other_date: String,
    #[column(name = "createdAt")]
    created_at: String,
    #[column(name = "updatedAt")]
    updated_at: String,
}

// integration-tests/tests/pg/common-pt2.ts:7243
#[tokio::test]
async fn issue_5699() {
    let db = connect(
        r#"create temporary table first_table (
            id serial primary key,
            name text not null,
            "createdAt" text not null,
            "updatedAt" text not null,
            "deletedAt" text not null
        );
        create temporary table second_table (
            id serial primary key,
            sn text not null,
            "otherDate" text not null,
            "myKey" text not null,
            fk_first_table integer references first_table (id)
        );
        create temporary view my_view as
            select first_table.id, name, sn, "myKey", "otherDate", "createdAt", "updatedAt"
            from first_table
            inner join second_table on fk_first_table = first_table.id
            where "deletedAt" is null;"#,
    )
    .await;

    let res = db
        .select(())
        .from(first_table)
        .where_(eq(first_table.id, 1))
        .limit(1)
        .optional()
        .await
        .unwrap();
    let res2 = db
        .select(())
        .from(second_table)
        .where_(eq(second_table.id, 1))
        .limit(1)
        .optional()
        .await
        .unwrap();
    let res3 = db
        .select(())
        .from(my_view)
        .where_(eq(my_view.id, 1))
        .limit(1)
        .optional()
        .await
        .unwrap();

    assert_eq!(res, None);
    assert_eq!(res2, None);
    assert_eq!(res3, None);
}
