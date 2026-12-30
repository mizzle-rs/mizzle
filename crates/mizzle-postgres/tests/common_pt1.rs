//! Cases ported from Drizzle's `integration-tests/tests/pg/common-pt1.ts`.

mod common;

use common::connect;
use jiff::civil::{DateTime, datetime};
use jiff::{SignedDuration, Timestamp};
use mizzle::prelude::*;
use mizzle::{FromSet, Interval, Numeric};
use serde_json::json;

/// Creates Drizzle's `users` table with `verified`, `jsonb` and
/// `created_at` under `name`.
fn create_users_with_created_at(name: &str) -> String {
    format!(
        "create temporary table {name} (
            id serial primary key,
            name text not null,
            verified boolean not null default false,
            jsonb jsonb,
            created_at timestamptz not null default now()
        );"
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
#[table(name = "users_1", ident = users_1)]
struct User1 {
    #[column(primary_key)]
    id: i32,
    name: String,
    verified: bool,
    jsonb: Option<serde_json::Value>,
    created_at: Timestamp,
}

// integration-tests/tests/pg/common-pt1.ts:147
#[tokio::test]
async fn select_all_fields() {
    let db = connect(&create_users_with_created_at("users_1")).await;

    let now = Timestamp::now();
    db.insert(users_1)
        .values(&PartialRow::new(users_1).set(users_1.name, "John"))
        .await
        .unwrap();
    let result = db.select(()).from(users_1).all().await.unwrap();

    assert_recent_time(result[0].created_at, now, 5000);
    assert_eq!(
        result,
        [User1 {
            id: 1,
            name: "John".to_owned(),
            verified: false,
            jsonb: None,
            created_at: result[0].created_at,
        }]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_2", ident = users_2)]
struct User2 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:167
#[tokio::test]
async fn select_sql() {
    let db = connect("create temporary table users_2 (id serial primary key, name text not null);")
        .await;

    db.insert(users_2)
        .values(&PartialRow::new(users_2).set(users_2.name, "John"))
        .await
        .unwrap();
    // Drizzle's untyped `sql` reads as `unknown`. Here a list needs the type.
    let res = db
        .select((sql!(String, "upper({})", users_2.name),))
        .from(users_2)
        .all()
        .await
        .unwrap();

    assert_eq!(res, [("JOHN".to_owned(),)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_3", ident = users_3)]
struct User3 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:181
#[tokio::test]
async fn select_typed_sql() {
    let db = connect("create temporary table users_3 (id serial primary key, name text not null);")
        .await;

    db.insert(users_3)
        .values(&PartialRow::new(users_3).set(users_3.name, "John"))
        .await
        .unwrap();
    let users_result = db
        .select((sql!(String, "upper({})", users_3.name),))
        .from(users_3)
        .all()
        .await
        .unwrap();

    assert_eq!(users_result, [("JOHN".to_owned(),)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_10", ident = users_10)]
struct User10 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_4", ident = users_4)]
struct User4 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

const CREATE_USERS_4: &str =
    "create temporary table users_4 (id serial primary key, name text not null);";

/// John, Jane and Jane, the rows of Drizzle's `inArray` cases.
fn john_jane_jane() -> [PartialRow<User4Table>; 3] {
    ["John", "Jane", "Jane"].map(|name| PartialRow::new(users_4).set(users_4.name, name))
}

// integration-tests/tests/pg/common-pt1.ts:198
#[tokio::test]
async fn select_with_empty_array_in_in_array() {
    let db = connect(CREATE_USERS_4).await;
    db.insert(users_4).values(&john_jane_jane()).await.unwrap();

    let no_ids: [i32; 0] = [];
    let result = db
        .select((sql!(String, "upper({})", users_4.name),))
        .from(users_4)
        .where_(in_array(users_4.id, no_ids))
        .all()
        .await
        .unwrap();

    assert_eq!(result, []);
}

// integration-tests/tests/pg/common-pt1.ts:217
#[tokio::test]
async fn select_with_empty_array_in_not_in_array() {
    let db = connect(CREATE_USERS_4).await;
    db.insert(users_4).values(&john_jane_jane()).await.unwrap();

    let no_ids: [i32; 0] = [];
    let result = db
        .select((sql!(String, "upper({})", users_4.name),))
        .from(users_4)
        .where_(not_in_array(users_4.id, no_ids))
        .all()
        .await
        .unwrap();

    assert_eq!(
        result,
        ["JOHN", "JANE", "JANE"].map(|name| (name.to_owned(),))
    );
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "users_distinct_101", ident = users_distinct_101)]
struct UserDistinct101 {
    id: i32,
    name: String,
    age: i32,
}

// integration-tests/tests/pg/common-pt1.ts:268
#[tokio::test]
async fn select_distinct() {
    let db = connect(
        "create temporary table users_distinct_101 (
            id integer not null,
            name text not null,
            age integer not null
        );",
    )
    .await;
    let user = |id, name: &str, age| UserDistinct101 {
        id,
        name: name.to_owned(),
        age,
    };

    db.insert(users_distinct_101)
        .values(&[
            user(1, "John", 24),
            user(1, "John", 24),
            user(2, "John", 25),
            user(1, "Jane", 24),
            user(1, "Jane", 26),
        ])
        .await
        .unwrap();
    let users1 = db
        .select_distinct(())
        .from(users_distinct_101)
        .order_by((users_distinct_101.id, users_distinct_101.name))
        .all()
        .await
        .unwrap();
    let users2 = db
        .select(())
        .from(users_distinct_101)
        .distinct_on(users_distinct_101.id)
        .order_by(users_distinct_101.id)
        .all()
        .await
        .unwrap();
    let users3 = db
        .select((users_distinct_101.name,))
        .from(users_distinct_101)
        .distinct_on(users_distinct_101.name)
        .order_by(users_distinct_101.name)
        .all()
        .await
        .unwrap();
    let users4 = db
        .select(())
        .from(users_distinct_101)
        .distinct_on((users_distinct_101.id, users_distinct_101.age))
        .order_by((users_distinct_101.id, users_distinct_101.age))
        .all()
        .await
        .unwrap();

    assert_eq!(
        users1,
        [
            user(1, "Jane", 24),
            user(1, "Jane", 26),
            user(1, "John", 24),
            user(2, "John", 25),
        ]
    );

    let ids: Vec<i32> = users2.iter().map(|user| user.id).collect();
    assert_eq!(ids, [1, 2]);

    assert_eq!(users3, [("Jane".to_owned(),), ("John".to_owned(),)]);

    assert_eq!(
        users4,
        [
            user(1, "John", 24),
            user(1, "Jane", 26),
            user(2, "John", 25),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "distinct_cast_order", ident = distinct_cast_order)]
struct DistinctCastOrder {
    id: i32,
    created_at: DateTime,
    amount: Numeric,
}

// integration-tests/tests/pg/common-pt1.ts:321
#[tokio::test]
async fn select_distinct_ordered_by_cast_columns() {
    let db = connect(
        "create temporary table distinct_cast_order (
            id integer not null,
            created_at timestamp(3) not null,
            amount numeric not null
        );",
    )
    .await;
    let noon = |day| datetime(2026, 10, day, 12, 0, 0, 0);
    let amount = |text: &str| text.parse::<Numeric>().unwrap();
    let row = |id, day, text| DistinctCastOrder {
        id,
        created_at: noon(day),
        amount: amount(text),
    };

    db.insert(distinct_cast_order)
        .values(&[
            row(1, 1, "9"),
            row(2, 2, "100"),
            row(2, 2, "100"),
            row(3, 3, "10"),
        ])
        .await
        .unwrap();
    let by_date = db
        .select_distinct((
            distinct_cast_order.id,
            distinct_cast_order.created_at,
            distinct_cast_order.amount,
        ))
        .from(distinct_cast_order)
        .order_by(desc(distinct_cast_order.created_at))
        .all()
        .await
        .unwrap();
    let by_amount = db
        .select_distinct((distinct_cast_order.id, distinct_cast_order.amount))
        .from(distinct_cast_order)
        .order_by(desc(distinct_cast_order.amount))
        .all()
        .await
        .unwrap();

    assert_eq!(
        by_date,
        [
            (3, noon(3), amount("10")),
            (2, noon(2), amount("100")),
            (1, noon(1), amount("9")),
        ]
    );
    assert_eq!(
        by_amount,
        [(2, amount("100")), (3, amount("10")), (1, amount("9"))]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "alias_cast_order")]
struct AliasCastOrder {
    id: i32,
    amount: Numeric,
}

// integration-tests/tests/pg/common-pt1.ts:359
#[tokio::test]
async fn order_by_aliased_cast_columns() {
    let db = connect(
        "create temporary table alias_cast_order (
            id integer not null,
            amount numeric not null
        );",
    )
    .await;
    let amount = |text: &str| text.parse::<Numeric>().unwrap();
    let row = |id, text| AliasCastOrder {
        id,
        amount: amount(text),
    };
    db.insert(alias_cast_order)
        .values(&[row(1, "9"), row(2, "100"), row(3, "10")])
        .await
        .unwrap();

    let amount_alias = alias_cast_order.amount.as_("amount_alias");
    let amount_sql = sql!(Numeric, "{}", alias_cast_order.amount).as_("amount_sql");
    let by_column_alias = db
        .select((alias_cast_order.id, amount_alias))
        .from(alias_cast_order)
        .order_by(desc(amount_alias))
        .all()
        .await
        .unwrap();
    let by_sql_alias = db
        .select((alias_cast_order.id, amount_sql.clone()))
        .from(alias_cast_order)
        .order_by(desc(amount_sql))
        .all()
        .await
        .unwrap();
    let by_distinct_alias = db
        .select_distinct((alias_cast_order.id, amount_alias))
        .from(alias_cast_order)
        .order_by(desc(amount_alias))
        .all()
        .await
        .unwrap();

    let expected = [(2, amount("100")), (3, amount("10")), (1, amount("9"))];
    assert_eq!(by_column_alias, expected);
    assert_eq!(by_sql_alias, expected);
    assert_eq!(by_distinct_alias, expected);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_6", ident = users_6)]
struct User6 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:395
#[tokio::test]
async fn insert_returning_sql() {
    let db = connect("create temporary table users_6 (id serial primary key, name text not null);")
        .await;

    let users_result = db
        .insert(users_6)
        .values(&PartialRow::new(users_6).set(users_6.name, "John"))
        .returning_columns((sql!(String, "upper({})", users_6.name),))
        .await
        .unwrap();

    assert_eq!(users_result, [("JOHN".to_owned(),)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_7", ident = users_7)]
struct User7 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:413
#[tokio::test]
async fn delete_returning_sql() {
    let db = connect("create temporary table users_7 (id serial primary key, name text not null);")
        .await;

    db.insert(users_7)
        .values(&PartialRow::new(users_7).set(users_7.name, "John"))
        .await
        .unwrap();
    let users_result = db
        .delete(users_7)
        .where_(eq(users_7.name, "John"))
        .returning_columns((sql!(String, "upper({})", users_7.name),))
        .await
        .unwrap();

    assert_eq!(users_result, [("JOHN".to_owned(),)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_8", ident = users_8)]
struct User8 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:432
#[tokio::test]
async fn update_returning_sql() {
    let db = connect("create temporary table users_8 (id serial primary key, name text not null);")
        .await;

    db.insert(users_8)
        .values(&PartialRow::new(users_8).set(users_8.name, "John"))
        .await
        .unwrap();
    let users_result = db
        .update(users_8)
        .set(users_8.name, "Jane")
        .where_(eq(users_8.name, "John"))
        .returning_columns((sql!(String, "upper({})", users_8.name),))
        .await
        .unwrap();

    assert_eq!(users_result, [("JANE".to_owned(),)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_9", ident = users_9)]
struct User9 {
    #[column(primary_key)]
    id: i32,
    name: String,
    verified: bool,
    jsonb: Option<serde_json::Value>,
    created_at: Timestamp,
}

// integration-tests/tests/pg/common-pt1.ts:452
#[tokio::test]
async fn update_with_returning_all_fields() {
    let db = connect(&create_users_with_created_at("users_9")).await;

    let now = Timestamp::now();
    db.insert(users_9)
        .values(&PartialRow::new(users_9).set(users_9.name, "John"))
        .await
        .unwrap();
    let users_result = db
        .update(users_9)
        .set(users_9.name, "Jane")
        .where_(eq(users_9.name, "John"))
        .returning()
        .await
        .unwrap();

    assert_recent_time(users_result[0].created_at, now, 300);
    assert_eq!(
        users_result,
        [User9 {
            id: 1,
            name: "Jane".to_owned(),
            verified: false,
            jsonb: None,
            created_at: users_result[0].created_at,
        }]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_9_p", ident = users_9_p)]
struct User9P {
    #[column(primary_key)]
    id: i32,
    name: String,
    verified: bool,
    jsonb: Option<serde_json::Value>,
    created_at: Timestamp,
}

#[derive(Placeholders)]
struct UserName {
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:479
#[tokio::test]
async fn update_with_placeholder_returning_all_fields() {
    let db = connect(&create_users_with_created_at("users_9_p")).await;

    let now = Timestamp::now();
    db.insert(users_9_p)
        .values(&PartialRow::new(users_9_p).set(users_9_p.name, "John"))
        .await
        .unwrap();
    let rename = db
        .update(users_9_p)
        .set(users_9_p.name, UserName::placeholders().name)
        .where_(eq(users_9_p.name, "John"))
        .returning()
        .prepare();
    let name = "Jane".to_owned();
    let users_result = rename.execute(&db, UserName { name }).await.unwrap();

    assert_recent_time(users_result[0].created_at, now, 5000);
    assert_eq!(
        users_result,
        [User9P {
            id: 1,
            name: "Jane".to_owned(),
            verified: false,
            jsonb: None,
            created_at: users_result[0].created_at,
        }]
    );
}

// integration-tests/tests/pg/common-pt1.ts:506
#[tokio::test]
async fn update_with_returning_partial() {
    let db =
        connect("create temporary table users_10 (id serial primary key, name text not null);")
            .await;

    db.insert(users_10)
        .values(&PartialRow::new(users_10).set(users_10.name, "John"))
        .await
        .unwrap();
    let users_result = db
        .update(users_10)
        .set(users_10.name, "Jane")
        .where_(eq(users_10.name, "John"))
        .returning_columns((users_10.id, users_10.name))
        .await
        .unwrap();

    assert_eq!(users_result, [(1, "Jane".to_owned())]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_11", ident = users_11)]
struct User11 {
    #[column(primary_key)]
    id: i32,
    name: String,
    verified: bool,
    jsonb: Option<serde_json::Value>,
    created_at: Timestamp,
}

// integration-tests/tests/pg/common-pt1.ts:527
#[tokio::test]
async fn delete_with_returning_all_fields() {
    let db = connect(&create_users_with_created_at("users_11")).await;

    let now = Timestamp::now();
    db.insert(users_11)
        .values(&PartialRow::new(users_11).set(users_11.name, "John"))
        .await
        .unwrap();
    let users_result = db
        .delete(users_11)
        .where_(eq(users_11.name, "John"))
        .returning()
        .await
        .unwrap();

    assert_recent_time(users_result[0].created_at, now, 300);
    assert_eq!(
        users_result,
        [User11 {
            id: 1,
            name: "John".to_owned(),
            verified: false,
            jsonb: None,
            created_at: users_result[0].created_at,
        }]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_12", ident = users_12)]
struct User12 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:550
#[tokio::test]
async fn delete_with_returning_partial() {
    let db =
        connect("create temporary table users_12 (id serial primary key, name text not null);")
            .await;

    db.insert(users_12)
        .values(&PartialRow::new(users_12).set(users_12.name, "John"))
        .await
        .unwrap();
    let users_result = db
        .delete(users_12)
        .where_(eq(users_12.name, "John"))
        .returning_columns((users_12.id, users_12.name))
        .await
        .unwrap();

    assert_eq!(users_result, [(1, "John".to_owned())]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_13", ident = users_13)]
struct User13 {
    #[column(primary_key)]
    id: i32,
    name: String,
    verified: bool,
    jsonb: Option<serde_json::Value>,
    created_at: Timestamp,
}

// integration-tests/tests/pg/common-pt1.ts:567
#[tokio::test]
async fn insert_select() {
    let db = connect(&create_users_with_created_at("users_13")).await;

    db.insert(users_13)
        .values(&PartialRow::new(users_13).set(users_13.name, "John"))
        .await
        .unwrap();
    let result = db.select(()).from(users_13).all().await.unwrap();
    assert_eq!(
        result,
        [User13 {
            id: 1,
            name: "John".to_owned(),
            verified: false,
            jsonb: None,
            created_at: result[0].created_at,
        }]
    );

    db.insert(users_13)
        .values(&PartialRow::new(users_13).set(users_13.name, "Jane"))
        .await
        .unwrap();
    let result2 = db.select(()).from(users_13).all().await.unwrap();
    assert_eq!(
        result2,
        [
            User13 {
                id: 1,
                name: "John".to_owned(),
                verified: false,
                jsonb: None,
                created_at: result2[0].created_at,
            },
            User13 {
                id: 2,
                name: "Jane".to_owned(),
                verified: false,
                jsonb: None,
                created_at: result2[1].created_at,
            },
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_14", ident = users_14)]
struct User14 {
    #[column(primary_key)]
    id: i32,
    name: String,
    jsonb: Option<serde_json::Value>,
}

// integration-tests/tests/pg/common-pt1.ts:592
#[tokio::test]
async fn json_insert() {
    let db = connect(
        "create temporary table users_14 (id serial primary key, name text not null, jsonb jsonb);",
    )
    .await;

    let john = PartialRow::new(users_14)
        .set(users_14.name, "John")
        .set(users_14.jsonb, Some(json!(["foo", "bar"])));
    db.insert(users_14).values(&john).await.unwrap();

    // Drizzle selects the three columns by name, which are all the columns.
    let result = db.select(()).from(users_14).all().await.unwrap();
    assert_eq!(
        result,
        [User14 {
            id: 1,
            name: "John".to_owned(),
            jsonb: Some(json!(["foo", "bar"])),
        }]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "cities_15", ident = cities_15)]
struct City15 {
    #[column(primary_key)]
    id: i32,
    name: String,
    state: Option<String>,
}

// integration-tests/tests/pg/common-pt1.ts:613
#[tokio::test]
async fn char_insert() {
    let db = connect(
        "create temporary table cities_15 (id serial primary key, name text not null, state char(2));",
    )
    .await;

    let austin = PartialRow::new(cities_15)
        .set(cities_15.name, "Austin")
        .set(cities_15.state, Some("TX".to_owned()));
    db.insert(cities_15).values(&austin).await.unwrap();

    // Drizzle selects the three columns by name, which are all the columns.
    let result = db.select(()).from(cities_15).all().await.unwrap();
    assert_eq!(
        result,
        [City15 {
            id: 1,
            name: "Austin".to_owned(),
            state: Some("TX".to_owned()),
        }]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "cities_16", ident = cities_16)]
struct City16 {
    #[column(primary_key)]
    id: i32,
    name: String,
    state: Option<String>,
}

// integration-tests/tests/pg/common-pt1.ts:630
#[tokio::test]
async fn char_update() {
    let db = connect(
        "create temporary table cities_16 (id serial primary key, name text not null, state char(2));",
    )
    .await;

    let austin = PartialRow::new(cities_16)
        .set(cities_16.name, "Austin")
        .set(cities_16.state, Some("TX".to_owned()));
    db.insert(cities_16).values(&austin).await.unwrap();
    db.update(cities_16)
        .set(cities_16.name, "Atlanta")
        .set(cities_16.state, Some("GA".to_owned()))
        .where_(eq(cities_16.id, 1))
        .await
        .unwrap();

    // Drizzle selects the three columns by name, which are all the columns.
    let result = db.select(()).from(cities_16).all().await.unwrap();
    assert_eq!(
        result,
        [City16 {
            id: 1,
            name: "Atlanta".to_owned(),
            state: Some("GA".to_owned()),
        }]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "cities_17", ident = cities_17)]
struct City17 {
    #[column(primary_key)]
    id: i32,
    name: String,
    state: Option<String>,
}

// integration-tests/tests/pg/common-pt1.ts:648
#[tokio::test]
async fn char_delete() {
    let db = connect(
        "create temporary table cities_17 (id serial primary key, name text not null, state char(2));",
    )
    .await;

    let austin = PartialRow::new(cities_17)
        .set(cities_17.name, "Austin")
        .set(cities_17.state, Some("TX".to_owned()));
    db.insert(cities_17).values(&austin).await.unwrap();
    db.delete(cities_17)
        .where_(eq(cities_17.state, Some("TX".to_owned())))
        .await
        .unwrap();

    let result = db.select(()).from(cities_17).all().await.unwrap();
    assert_eq!(result, []);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_18", ident = users_18)]
struct User18 {
    #[column(primary_key)]
    id: i32,
    name: String,
    verified: bool,
    jsonb: Option<serde_json::Value>,
    created_at: Timestamp,
}

// integration-tests/tests/pg/common-pt1.ts:666
#[tokio::test]
async fn insert_with_overridden_default_values() {
    let db = connect(&create_users_with_created_at("users_18")).await;

    let john = PartialRow::new(users_18)
        .set(users_18.name, "John")
        .set(users_18.verified, true);
    db.insert(users_18).values(&john).await.unwrap();
    let result = db.select(()).from(users_18).all().await.unwrap();

    assert_eq!(
        result,
        [User18 {
            id: 1,
            name: "John".to_owned(),
            verified: true,
            jsonb: None,
            created_at: result[0].created_at,
        }]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_19", ident = users_19)]
struct User19 {
    #[column(primary_key)]
    id: i32,
    name: String,
    verified: bool,
    jsonb: Option<serde_json::Value>,
}

// integration-tests/tests/pg/common-pt1.ts:757
#[tokio::test]
async fn insert_many() {
    let db = connect(
        "create temporary table users_19 (
            id serial primary key,
            name text not null,
            verified boolean not null default false,
            jsonb jsonb
        );",
    )
    .await;

    db.insert(users_19)
        .values(&[
            PartialRow::new(users_19).set(users_19.name, "John"),
            PartialRow::new(users_19)
                .set(users_19.name, "Bruce")
                .set(users_19.jsonb, Some(json!(["foo", "bar"]))),
            PartialRow::new(users_19).set(users_19.name, "Jane"),
            PartialRow::new(users_19)
                .set(users_19.name, "Austin")
                .set(users_19.verified, true),
        ])
        .await
        .unwrap();
    // Drizzle selects the four columns by name, which are all the columns.
    let result = db.select(()).from(users_19).all().await.unwrap();

    let user = |id, name: &str, jsonb, verified| User19 {
        id,
        name: name.to_owned(),
        verified,
        jsonb,
    };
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
#[table(name = "users_20", ident = users_20)]
struct User20 {
    #[column(primary_key)]
    id: i32,
    name: String,
    verified: bool,
    jsonb: Option<serde_json::Value>,
}

// integration-tests/tests/pg/common-pt1.ts:792
#[tokio::test]
async fn insert_many_with_returning() {
    let db = connect(
        "create temporary table users_20 (
            id serial primary key,
            name text not null,
            verified boolean not null default false,
            jsonb jsonb
        );",
    )
    .await;

    let result = db
        .insert(users_20)
        .values(&[
            PartialRow::new(users_20).set(users_20.name, "John"),
            PartialRow::new(users_20)
                .set(users_20.name, "Bruce")
                .set(users_20.jsonb, Some(json!(["foo", "bar"]))),
            PartialRow::new(users_20).set(users_20.name, "Jane"),
            PartialRow::new(users_20)
                .set(users_20.name, "Austin")
                .set(users_20.verified, true),
        ])
        .returning_columns((
            users_20.id,
            users_20.name,
            users_20.jsonb,
            users_20.verified,
        ))
        .await
        .unwrap();

    assert_eq!(
        result,
        [
            (1, "John".to_owned(), None, false),
            (2, "Bruce".to_owned(), Some(json!(["foo", "bar"])), false),
            (3, "Jane".to_owned(), None, false),
            (4, "Austin".to_owned(), None, true),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_121", ident = users_121)]
struct User121 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:825
#[tokio::test]
async fn select_with_group_by_as_field() {
    let db = connect(
        "create temporary table users_121 (id serial primary key, name text not null);
        insert into users_121 (name) values ('John'), ('Jane'), ('Jane');",
    )
    .await;

    let result = db
        .select((users_121.name,))
        .from(users_121)
        .group_by(users_121.name)
        .all()
        .await
        .unwrap();

    assert_eq!(result, [("Jane".to_owned(),), ("John".to_owned(),)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_122", ident = users_122)]
struct User122 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:843
#[tokio::test]
async fn select_with_exists() {
    let db = connect(
        "create temporary table users_122 (id serial primary key, name text not null);
        insert into users_122 (name) values ('John'), ('Jane'), ('Jane');",
    )
    .await;

    let user = users_122.alias::<UserAlias>();
    let result = db
        .select((users_122.name,))
        .from(users_122)
        .where_(exists(
            db.select((sql!(i32, "1"),))
                .from(user)
                .correlated_with(users_122)
                .where_(and([eq(users_122.name, "John"), eq(user.id, users_122.id)])),
        ))
        .all()
        .await
        .unwrap();

    assert_eq!(result, [("John".to_owned(),)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_23", ident = users_23)]
struct User23 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:863
#[tokio::test]
async fn select_with_group_by_as_sql() {
    let db = connect(
        "create temporary table users_23 (id serial primary key, name text not null);
        insert into users_23 (name) values ('John'), ('Jane'), ('Jane');",
    )
    .await;

    let result = db
        .select((users_23.name,))
        .from(users_23)
        .group_by(sql!(String, "{}", users_23.name))
        .all()
        .await
        .unwrap();

    assert_eq!(result, [("Jane".to_owned(),), ("John".to_owned(),)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_24", ident = users_24)]
struct User24 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:881
#[tokio::test]
async fn select_with_group_by_as_sql_column() {
    let db = connect(
        "create temporary table users_24 (id serial primary key, name text not null);
        insert into users_24 (name) values ('John'), ('Jane'), ('Jane');",
    )
    .await;

    let result = db
        .select((users_24.name,))
        .from(users_24)
        .group_by((sql!(String, "{}", users_24.name), users_24.id))
        .order_by(users_24.name)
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
#[table(name = "users_25", ident = users_25)]
struct User25 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:900
#[tokio::test]
async fn select_with_group_by_as_column_sql() {
    let db = connect(
        "create temporary table users_25 (id serial primary key, name text not null);
        insert into users_25 (name) values ('John'), ('Jane'), ('Jane');",
    )
    .await;

    let result = db
        .select((users_25.name,))
        .from(users_25)
        .group_by((users_25.id, sql!(String, "{}", users_25.name)))
        .order_by(users_25.name)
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
#[table(name = "users_26", ident = users_26)]
struct User26 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:919
#[tokio::test]
async fn select_with_group_by_complex_query() {
    let db = connect(
        "create temporary table users_26 (id serial primary key, name text not null);
        insert into users_26 (name) values ('John'), ('Jane'), ('Jane');",
    )
    .await;

    let result = db
        .select((users_26.name,))
        .from(users_26)
        .group_by((users_26.id, sql!(String, "{}", users_26.name)))
        .order_by(asc(users_26.name))
        .limit(1)
        .all()
        .await
        .unwrap();

    assert_eq!(result, [("Jane".to_owned(),)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_27", ident = users_27)]
struct User27 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:939
#[tokio::test]
async fn build_query() {
    let db = connect("").await;

    let query = db
        .select((users_27.id, users_27.name))
        .from(users_27)
        .group_by((users_27.id, users_27.name))
        .to_sql();

    assert_eq!(
        query,
        (
            r#"select "id", "name" from "users_27" group by "users_27"."id", "users_27"."name""#
                .to_owned(),
            vec![]
        )
    );
}

/// Drizzle's two tables share the SQL name `table`, so the Rust structs get
/// their own table values.
#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never selected"
)]
mod two_tables_named_table {
    use mizzle::Table;

    #[derive(Table)]
    #[table(name = "table", ident = t1)]
    pub struct T1 {
        #[column(primary_key)]
        pub id: String,
    }

    #[derive(Table)]
    #[table(name = "table", ident = t2)]
    pub struct T2 {
        #[column(primary_key)]
        pub id: String,
        pub name: Option<String>,
    }
}

use two_tables_named_table::{T1, T2, t1, t2};

// integration-tests/tests/pg/common-pt1.ts:960
#[tokio::test]
async fn two_consecutive_use_of_to_sql() {
    let db = connect("").await;

    let query1 = db.insert(t1).values(&T1 { id: "1".to_owned() }).to_sql();
    assert_eq!(
        query1,
        (
            r#"insert into "table" ("id") values ($1)"#.to_owned(),
            vec![Value::Text("1".to_owned())]
        )
    );

    let row2 = T2 {
        id: "1".to_owned(),
        name: Some("test".to_owned()),
    };
    let query2 = db.insert(t2).values(&row2).to_sql();
    assert_eq!(
        query2,
        (
            r#"insert into "table" ("id", "name") values ($1, $2)"#.to_owned(),
            vec![Value::Text("1".to_owned()), Value::Text("test".to_owned())]
        )
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_128", ident = users_128)]
struct User128 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:978
#[tokio::test]
async fn insert_sql() {
    let db =
        connect("create temporary table users_128 (id serial primary key, name text not null);")
            .await;

    db.insert(users_128)
        .values(&PartialRow::new(users_128).set(users_128.name, sql!("{}", "John")))
        .await
        .unwrap();
    let result = db.select(()).from(users_128).all().await.unwrap();

    assert_eq!(
        result,
        [User128 {
            id: 1,
            name: "John".to_owned(),
        }]
    );
}

/// Drizzle's `alias(users, 'customer')`.
struct Customer;

impl Alias for Customer {
    const NAME: &'static str = "customer";
}

/// Drizzle's `alias(users, 'user')`.
struct UserAlias;

impl Alias for UserAlias {
    const NAME: &'static str = "user";
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_29", ident = users_29)]
struct User29 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:991
#[tokio::test]
async fn partial_join_with_alias() {
    let db = connect(
        "create temporary table users_29 (id serial primary key, name text not null);
        insert into users_29 values (10, 'Ivan'), (11, 'Hans');",
    )
    .await;
    let customer = users_29.alias::<Customer>();

    let result = db
        .select(((users_29.id, users_29.name), (customer.id, customer.name)))
        .from(users_29)
        .left_join(customer, eq(customer.id, 11))
        .where_(eq(users_29.id, 10))
        .all()
        .await
        .unwrap();

    assert_eq!(
        result,
        [((10, "Ivan".to_owned()), Some((11, "Hans".to_owned())))]
    );
}

// Drizzle's `pgTableCreator` prefixes the SQL name with `prefixed_`.
#[derive(Debug, PartialEq, Table)]
#[table(name = "prefixed_users_30", ident = users_30)]
struct User30 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:1025
#[tokio::test]
async fn full_join_with_alias() {
    let db = connect(
        "create temporary table prefixed_users_30 (id serial primary key, name text not null);",
    )
    .await;
    let customers = users_30.alias::<Customer>();

    db.insert(users_30)
        .values(&[
            User30 {
                id: 10,
                name: "Ivan".to_owned(),
            },
            User30 {
                id: 11,
                name: "Hans".to_owned(),
            },
        ])
        .await
        .unwrap();
    let result = db
        .select(())
        .from(users_30)
        .left_join(customers, eq(customers.id, 11))
        .where_(eq(users_30.id, 10))
        .all()
        .await
        .unwrap();

    assert_eq!(
        result,
        [(
            User30 {
                id: 10,
                name: "Ivan".to_owned(),
            },
            Some(User30 {
                id: 11,
                name: "Hans".to_owned(),
            }),
        )]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "prefixed_users_31", ident = users_31)]
struct User31 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:1056
#[tokio::test]
async fn select_from_alias() {
    let db = connect(
        "create temporary table prefixed_users_31 (id serial primary key, name text not null);",
    )
    .await;
    let user = users_31.alias::<UserAlias>();
    let customers = users_31.alias::<Customer>();

    db.insert(users_31)
        .values(&[
            User31 {
                id: 10,
                name: "Ivan".to_owned(),
            },
            User31 {
                id: 11,
                name: "Hans".to_owned(),
            },
        ])
        .await
        .unwrap();
    let result = db
        .select(())
        .from(user)
        .left_join(customers, eq(customers.id, 11))
        .where_(eq(user.id, 10))
        .all()
        .await
        .unwrap();

    assert_eq!(
        result,
        [(
            User31 {
                id: 10,
                name: "Ivan".to_owned(),
            },
            Some(User31 {
                id: 11,
                name: "Hans".to_owned(),
            }),
        )]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_32", ident = users_32)]
struct User32 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:1088
#[tokio::test]
async fn insert_with_spaces() {
    let db =
        connect("create temporary table users_32 (id serial primary key, name text not null);")
            .await;

    db.insert(users_32)
        .values(&PartialRow::new(users_32).set(users_32.name, sql!("'Jo   h     n'")))
        .await
        .unwrap();
    let result = db.select(()).from(users_32).all().await.unwrap();

    assert_eq!(
        result,
        [User32 {
            id: 1,
            name: "Jo   h     n".to_owned(),
        }]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_33", ident = users_33)]
struct User33 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:1102
#[tokio::test]
async fn prepared_statement() {
    let db =
        connect("create temporary table users_33 (id serial primary key, name text not null);")
            .await;
    db.insert(users_33)
        .values(&PartialRow::new(users_33).set(users_33.name, "John"))
        .await
        .unwrap();

    let statement = db
        .select((users_33.id, users_33.name))
        .from(users_33)
        .prepare();
    let result = statement.execute(&db, ()).await.unwrap();

    assert_eq!(result, [(1, "John".to_owned())]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_33_nmls", ident = users_33_nmls)]
struct User33Nmls {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:1123
#[tokio::test]
async fn nameless_prepared_statement() {
    let db = connect(
        "create temporary table users_33_nmls (id serial primary key, name text not null);",
    )
    .await;
    db.insert(users_33_nmls)
        .values(&PartialRow::new(users_33_nmls).set(users_33_nmls.name, "John"))
        .await
        .unwrap();

    let statement = db
        .select((users_33_nmls.id, users_33_nmls.name))
        .from(users_33_nmls)
        .prepare();
    let result1 = statement.execute(&db, ()).await.unwrap();
    let result2 = statement.execute(&db, ()).await.unwrap();

    assert_eq!(result1, [(1, "John".to_owned())]);
    assert_eq!(result2, [(1, "John".to_owned())]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_34", ident = users_34)]
struct User34 {
    #[column(primary_key)]
    id: i32,
    name: String,
    jsonb: Option<serde_json::Value>,
}

#[derive(Placeholders)]
struct UserJson {
    jsonb: Option<serde_json::Value>,
}

// integration-tests/tests/pg/common-pt1.ts:1146
#[tokio::test]
async fn insert_placeholders_on_columns_with_encoder() {
    let db = connect(
        "create temporary table users_34 (id serial primary key, name text not null, jsonb jsonb);",
    )
    .await;

    let row = PartialRow::new(users_34)
        .set(users_34.name, "John")
        .set(users_34.jsonb, UserJson::placeholders().jsonb);
    let statement = db.insert(users_34).values(&row).prepare();
    let jsonb = Some(json!(["foo", "bar"]));
    statement.execute(&db, UserJson { jsonb }).await.unwrap();

    let result = db
        .select((users_34.id, users_34.jsonb))
        .from(users_34)
        .all()
        .await
        .unwrap();
    assert_eq!(result, [(1, Some(json!(["foo", "bar"])))]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_35", ident = users_35)]
struct User35 {
    #[column(primary_key)]
    id: i32,
    name: String,
    verified: bool,
}

// integration-tests/tests/pg/common-pt1.ts:1174
#[tokio::test]
async fn prepared_statement_reuse() {
    let db = connect(
        "create temporary table users_35 (
            id serial primary key,
            name text not null,
            verified boolean not null default false
        );",
    )
    .await;

    let row = PartialRow::new(users_35)
        .set(users_35.verified, true)
        .set(users_35.name, UserName::placeholders().name);
    let stmt = db.insert(users_35).values(&row).prepare();
    for i in 0..10 {
        let name = format!("John {i}");
        assert_eq!(stmt.execute(&db, UserName { name }).await.unwrap(), 1);
    }

    let result = db
        .select(())
        .from(users_35)
        .order_by(users_35.id)
        .all()
        .await
        .unwrap();
    let john = |i| User35 {
        id: i + 1,
        name: format!("John {i}"),
        verified: true,
    };
    assert_eq!(result, (0..10).map(john).collect::<Vec<_>>());
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_36", ident = users_36)]
struct User36 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Placeholders)]
struct UserId {
    id: i32,
}

// integration-tests/tests/pg/common-pt1.ts:1217
#[tokio::test]
async fn prepared_statement_with_placeholder_in_where() {
    let db =
        connect("create temporary table users_36 (id serial primary key, name text not null);")
            .await;
    db.insert(users_36)
        .values(&PartialRow::new(users_36).set(users_36.name, "John"))
        .await
        .unwrap();

    let stmt = db
        .select((users_36.id, users_36.name))
        .from(users_36)
        .where_(eq(users_36.id, UserId::placeholders().id))
        .prepare();
    let result = stmt.execute(&db, UserId { id: 1 }).await.unwrap();

    assert_eq!(result, [(1, "John".to_owned())]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_37", ident = users_37)]
struct User37 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Placeholders)]
struct UserIdAndLimit {
    id: i32,
    limit: i64,
}

// integration-tests/tests/pg/common-pt1.ts:1239
#[tokio::test]
async fn prepared_statement_with_placeholder_in_limit() {
    let db =
        connect("create temporary table users_37 (id serial primary key, name text not null);")
            .await;
    db.insert(users_37)
        .values(&PartialRow::new(users_37).set(users_37.name, "John"))
        .await
        .unwrap();

    let input = UserIdAndLimit::placeholders();
    let stmt = db
        .select((users_37.id, users_37.name))
        .from(users_37)
        .where_(eq(users_37.id, input.id))
        .limit(input.limit)
        .prepare();
    let values = UserIdAndLimit { id: 1, limit: 1 };
    let result = stmt.execute(&db, values).await.unwrap();

    assert_eq!(result, [(1, "John".to_owned())]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_38", ident = users_38)]
struct User38 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Placeholders)]
struct UsersOffset {
    offset: i64,
}

// integration-tests/tests/pg/common-pt1.ts:1264
#[tokio::test]
async fn prepared_statement_with_placeholder_in_offset() {
    let db =
        connect("create temporary table users_38 (id serial primary key, name text not null);")
            .await;
    let row = |name: &str| PartialRow::new(users_38).set(users_38.name, name);
    db.insert(users_38)
        .values(&[row("John"), row("John1")])
        .await
        .unwrap();

    let stmt = db
        .select((users_38.id, users_38.name))
        .from(users_38)
        .offset(UsersOffset::placeholders().offset)
        .prepare();
    let result = stmt.execute(&db, UsersOffset { offset: 1 }).await.unwrap();

    assert_eq!(result, [(2, "John1".to_owned())]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_39", ident = users_39)]
struct User39 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Placeholders)]
struct LimitOffset {
    limit: i64,
    offset: i64,
}

// integration-tests/tests/pg/common-pt1.ts:1287. Every query here is what
// Drizzle calls dynamic.
#[tokio::test]
async fn prepared_statement_built_using_dynamic() {
    fn with_limit_offset<S: FromSet, D, C>(query: Select<S, D, C>) -> Select<S, D, C> {
        let input = LimitOffset::placeholders();
        query.limit(input.limit).offset(input.offset)
    }

    let db =
        connect("create temporary table users_39 (id serial primary key, name text not null);")
            .await;
    let row = |name: &str| PartialRow::new(users_39).set(users_39.name, name);
    db.insert(users_39)
        .values(&[row("John"), row("John1")])
        .await
        .unwrap();

    let query = db.select((users_39.id, users_39.name)).from(users_39);
    let stmt = with_limit_offset(query).prepare();
    let values = LimitOffset {
        limit: 1,
        offset: 1,
    };
    let result = stmt.execute(&db, values).await.unwrap();

    assert_eq!(result, [(2, "John1".to_owned())]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_391", ident = users_391)]
struct User391 {
    #[column(primary_key)]
    id: i32,
    name: String,
    created_at: Timestamp,
}

#[derive(Placeholders)]
struct TimeWindow {
    time_window: Interval,
}

// integration-tests/tests/pg/common-pt1.ts:1316. The placeholder holds an
// `Interval`, where Drizzle sends the text `40 days`.
#[tokio::test]
async fn prepared_statement_with_placeholder_in_a_where_expression() {
    let db = connect(
        "create temporary table users_391 (
            id serial primary key,
            name text not null,
            created_at timestamptz not null default now()
        );",
    )
    .await;
    db.insert(users_391)
        .values(&PartialRow::new(users_391).set(users_391.name, "John"))
        .await
        .unwrap();

    let time_window = TimeWindow::placeholders().time_window;
    let stmt = db
        .select(())
        .from(users_391)
        .where_(lt(
            users_391.created_at,
            sql!("now() - {}::interval", time_window),
        ))
        .prepare();
    let days = |days| TimeWindow {
        time_window: Interval {
            months: 0,
            days,
            microseconds: 0,
        },
    };

    assert_eq!(stmt.execute(&db, days(40)).await.unwrap(), []);
    // Not in Drizzle's test: a window that ends tomorrow finds the row.
    assert_eq!(stmt.execute(&db, days(-1)).await.unwrap().len(), 1);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_392", ident = users_392)]
struct User392 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Placeholders)]
struct UserNames {
    names: Vec<String>,
}

// integration-tests/tests/pg/common-pt1.ts:1337, which Drizzle skips as
// `postponed`, because its `in $1` is a syntax error. The empty list is not in
// Drizzle's test.
#[tokio::test]
async fn prepared_statement_with_placeholder_in_in_array() {
    let db =
        connect("create temporary table users_392 (id serial primary key, name text not null);")
            .await;
    let row = |name: &str| PartialRow::new(users_392).set(users_392.name, name);
    db.insert(users_392)
        .values(&[row("John"), row("John1")])
        .await
        .unwrap();

    let input = UserNames::placeholders();
    let names = || db.select((users_392.name,)).from(users_392);
    let listed = names()
        .where_(in_array(users_392.name, input.names))
        .prepare();
    let others = names()
        .where_(not_in_array(users_392.name, input.names))
        .prepare();
    let values = |names: &[&str]| UserNames {
        names: names.iter().map(|name| (*name).to_owned()).collect(),
    };
    let (john, john1) = (("John".to_owned(),), ("John1".to_owned(),));

    let result = listed.execute(&db, values(&["John", "John1"])).await;
    assert_eq!(result.unwrap(), [john.clone(), john1.clone()]);
    let result = listed.execute(&db, values(&[])).await;
    assert_eq!(result.unwrap(), []);

    let result = others.execute(&db, values(&["John"])).await;
    assert_eq!(result.unwrap(), std::slice::from_ref(&john1));
    let result = others.execute(&db, values(&[])).await;
    assert_eq!(result.unwrap(), [john, john1]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_42", ident = users_42)]
struct User42 {
    #[column(primary_key)]
    id: i32,
    name: Option<String>,
    state: Option<String>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_43", ident = users_43)]
struct User43 {
    #[column(primary_key)]
    id: i32,
    name: Option<String>,
    state: Option<String>,
}

// integration-tests/tests/pg/common-pt1.ts:1359
#[tokio::test]
async fn insert_all_defaults_in_1_row() {
    let db = connect(
        "create temporary table users_42 (id serial primary key, name text default 'Dan', state text);",
    )
    .await;

    db.insert(users_42)
        .values(&PartialRow::new(users_42))
        .await
        .unwrap();

    let res = db.select(()).from(users_42).all().await.unwrap();
    assert_eq!(
        res,
        [User42 {
            id: 1,
            name: Some("Dan".to_owned()),
            state: None,
        }]
    );
}

// integration-tests/tests/pg/common-pt1.ts:1375
#[tokio::test]
async fn insert_all_defaults_in_multiple_rows() {
    let db = connect(
        "create temporary table users_43 (id serial primary key, name text default 'Dan', state text);",
    )
    .await;

    db.insert(users_43)
        .values(&[PartialRow::new(users_43), PartialRow::new(users_43)])
        .await
        .unwrap();

    let res = db
        .select(())
        .from(users_43)
        .order_by(users_43.id)
        .all()
        .await
        .unwrap();
    let dan = |id| User43 {
        id,
        name: Some("Dan".to_owned()),
        state: None,
    };
    assert_eq!(res, [dan(1), dan(2)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_48", ident = users_48)]
struct User48 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:1391
#[tokio::test]
async fn insert_with_on_conflict_do_update() {
    let db =
        connect("create temporary table users_48 (id serial primary key, name text not null);")
            .await;
    db.insert(users_48)
        .values(&PartialRow::new(users_48).set(users_48.name, "John"))
        .await
        .unwrap();

    let john = User48 {
        id: 1,
        name: "John".to_owned(),
    };
    db.insert(users_48)
        .values(&john)
        .on_conflict_do_update(DoUpdate::target(users_48.id).set(users_48.name, "John1"))
        .await
        .unwrap();

    let res = db
        .select(())
        .from(users_48)
        .where_(eq(users_48.id, 1))
        .all()
        .await
        .unwrap();
    assert_eq!(
        res,
        [User48 {
            id: 1,
            name: "John1".to_owned(),
        }]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_48_p", ident = users_48_p)]
struct User48P {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:1414
#[tokio::test]
async fn insert_with_on_conflict_do_update_placeholder() {
    let db =
        connect("create temporary table users_48_p (id serial primary key, name text not null);")
            .await;
    db.insert(users_48_p)
        .values(&PartialRow::new(users_48_p).set(users_48_p.name, "John"))
        .await
        .unwrap();

    let john = User48P {
        id: 1,
        name: "John".to_owned(),
    };
    let new_name = UserName::placeholders().name;
    let upsert = db
        .insert(users_48_p)
        .values(&john)
        .on_conflict_do_update(DoUpdate::target(users_48_p.id).set(users_48_p.name, new_name))
        .prepare();
    let name = "John1".to_owned();
    upsert.execute(&db, UserName { name }).await.unwrap();

    let res = db
        .select((users_48_p.id, users_48_p.name))
        .from(users_48_p)
        .where_(eq(users_48_p.id, 1))
        .all()
        .await
        .unwrap();
    assert_eq!(res, [(1, "John1".to_owned())]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_49", ident = users_49)]
struct User49 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:1438
#[tokio::test]
async fn insert_with_on_conflict_do_nothing() {
    let db =
        connect("create temporary table users_49 (id serial primary key, name text not null);")
            .await;
    db.insert(users_49)
        .values(&PartialRow::new(users_49).set(users_49.name, "John"))
        .await
        .unwrap();

    let john = User49 {
        id: 1,
        name: "John".to_owned(),
    };
    db.insert(users_49)
        .values(&john)
        .on_conflict_do_nothing(DoNothing::any())
        .await
        .unwrap();

    let res = db
        .select(())
        .from(users_49)
        .where_(eq(users_49.id, 1))
        .all()
        .await
        .unwrap();
    assert_eq!(res, [john]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_50", ident = users_50)]
struct User50 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:1458
#[tokio::test]
async fn insert_with_on_conflict_do_nothing_and_target() {
    let db =
        connect("create temporary table users_50 (id serial primary key, name text not null);")
            .await;
    db.insert(users_50)
        .values(&PartialRow::new(users_50).set(users_50.name, "John"))
        .await
        .unwrap();

    let john = User50 {
        id: 1,
        name: "John".to_owned(),
    };
    db.insert(users_50)
        .values(&john)
        .on_conflict_do_nothing(DoNothing::target(users_50.id))
        .await
        .unwrap();

    let res = db
        .select(())
        .from(users_50)
        .where_(eq(users_50.id, 1))
        .all()
        .await
        .unwrap();
    assert_eq!(res, [john]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "on_conflict_nothing_composite")]
struct NothingComposite {
    a: i32,
    b: i32,
    name: String,
}

fn nothing_composite(a: i32, b: i32, name: &str) -> NothingComposite {
    NothingComposite {
        a,
        b,
        name: name.to_owned(),
    }
}

// integration-tests/tests/pg/common-pt1.ts:1481
#[tokio::test]
async fn insert_with_on_conflict_do_nothing_and_composite_target() {
    let db = connect(
        "create temporary table on_conflict_nothing_composite (a integer not null, b integer not null, name text not null, primary key (a, b));",
    )
    .await;
    let table = on_conflict_nothing_composite;
    db.insert(table)
        .values(&nothing_composite(1, 1, "John"))
        .await
        .unwrap();

    db.insert(table)
        .values(&[
            nothing_composite(1, 1, "Jane"),
            nothing_composite(1, 2, "Jane"),
        ])
        .on_conflict_do_nothing(DoNothing::target((table.a, table.b)))
        .await
        .unwrap();

    let res = db
        .select(())
        .from(table)
        .order_by(table.b)
        .all()
        .await
        .unwrap();
    assert_eq!(
        res,
        [
            nothing_composite(1, 1, "John"),
            nothing_composite(1, 2, "Jane")
        ]
    );
}

/// Drizzle's table for the partial unique index cases: `email` is unique
/// among rows whose `deleted_at` is null.
fn create_soft_deleted(table: &str) -> String {
    format!(
        "create temporary table {table} (id integer primary key, email text not null, note text, deleted_at integer);
         create unique index {table}_email_idx on {table} (email) where deleted_at is null;"
    )
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "on_conflict_nothing_where")]
struct NothingWhere {
    #[column(primary_key)]
    id: i32,
    email: String,
    note: Option<String>,
    deleted_at: Option<i32>,
}

fn nothing_where(id: i32, deleted_at: Option<i32>) -> NothingWhere {
    NothingWhere {
        id,
        email: "john@example.com".to_owned(),
        note: None,
        deleted_at,
    }
}

// integration-tests/tests/pg/common-pt1.ts:1505
// Drizzle's `where` of `onConflictDoNothing` is the target's, so it ports to
// `target_where` (decision #41).
#[tokio::test]
async fn insert_with_on_conflict_do_nothing_and_target_and_where() {
    let db = connect(&create_soft_deleted("on_conflict_nothing_where")).await;
    let table = on_conflict_nothing_where;
    db.insert(table)
        .values(&nothing_where(1, Some(1)))
        .await
        .unwrap();
    db.insert(table)
        .values(&nothing_where(2, None))
        .await
        .unwrap();

    db.insert(table)
        .values(&nothing_where(3, None))
        .on_conflict_do_nothing(
            DoNothing::target(table.email).target_where(is_null(table.deleted_at)),
        )
        .await
        .unwrap();

    let res = db
        .select(())
        .from(table)
        .order_by(table.id)
        .all()
        .await
        .unwrap();
    let ids: Vec<i32> = res.iter().map(|row| row.id).collect();
    assert_eq!(ids, [1, 2]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "on_conflict_update_composite")]
struct UpdateComposite {
    a: i32,
    b: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:1534
#[tokio::test]
async fn insert_with_on_conflict_do_update_and_composite_target() {
    let db = connect(
        "create temporary table on_conflict_update_composite (a integer not null, b integer not null, name text not null, primary key (a, b));",
    )
    .await;
    let table = on_conflict_update_composite;
    let row = |name: &str| UpdateComposite {
        a: 1,
        b: 1,
        name: name.to_owned(),
    };
    db.insert(table).values(&row("John")).await.unwrap();

    db.insert(table)
        .values(&row("Jane"))
        .on_conflict_do_update(DoUpdate::target((table.a, table.b)).set(table.name, "Updated"))
        .await
        .unwrap();

    assert_eq!(
        db.select(()).from(table).all().await.unwrap(),
        [row("Updated")]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "on_conflict_target_where")]
struct TargetWhere {
    #[column(primary_key)]
    id: i32,
    email: String,
    note: Option<String>,
    deleted_at: Option<i32>,
}

fn target_where_row(id: i32, deleted_at: Option<i32>) -> TargetWhere {
    TargetWhere {
        id,
        email: "john@example.com".to_owned(),
        note: None,
        deleted_at,
    }
}

// integration-tests/tests/pg/common-pt1.ts:1556
#[tokio::test]
async fn insert_with_on_conflict_do_update_and_target_where() {
    let db = connect(&create_soft_deleted("on_conflict_target_where")).await;
    let table = on_conflict_target_where;
    db.insert(table)
        .values(&target_where_row(1, Some(1)))
        .await
        .unwrap();
    db.insert(table)
        .values(&target_where_row(2, None))
        .await
        .unwrap();

    db.insert(table)
        .values(&target_where_row(3, None))
        .on_conflict_do_update(
            DoUpdate::target(table.email)
                .target_where(is_null(table.deleted_at))
                .set(table.note, Some("Updated".to_owned())),
        )
        .await
        .unwrap();

    let res = db
        .select(())
        .from(table)
        .order_by(table.id)
        .all()
        .await
        .unwrap();
    let ids_and_notes: Vec<(i32, Option<String>)> =
        res.into_iter().map(|row| (row.id, row.note)).collect();
    assert_eq!(ids_and_notes, [(1, None), (2, Some("Updated".to_owned()))]);
}

/// `id`, `name` and `version`, the shape of Drizzle's `setWhere`, `where`
/// and `returning` cases, each under its own table name.
const CREATE_VERSIONED: &str =
    "(id integer primary key, name text not null, version integer not null);";

#[derive(Debug, PartialEq, Table)]
#[table(name = "on_conflict_set_where")]
struct SetWhere {
    #[column(primary_key)]
    id: i32,
    name: String,
    version: i32,
}

fn set_where_row(id: i32, name: &str, version: i32) -> SetWhere {
    SetWhere {
        id,
        name: name.to_owned(),
        version,
    }
}

// integration-tests/tests/pg/common-pt1.ts:1589
#[tokio::test]
async fn insert_with_on_conflict_do_update_and_set_where() {
    let db = connect(&format!(
        "create temporary table on_conflict_set_where {CREATE_VERSIONED}"
    ))
    .await;
    let table = on_conflict_set_where;
    db.insert(table)
        .values(&[set_where_row(1, "John", 1), set_where_row(2, "Jane", 2)])
        .await
        .unwrap();

    db.insert(table)
        .values(&[set_where_row(1, "John1", 3), set_where_row(2, "Jane1", 3)])
        .on_conflict_do_update(
            DoUpdate::target(table.id)
                .set(table.name, "Updated")
                .set_where(eq(table.version, 1)),
        )
        .await
        .unwrap();

    let res = db
        .select(())
        .from(table)
        .order_by(table.id)
        .all()
        .await
        .unwrap();
    assert_eq!(
        res,
        [set_where_row(1, "Updated", 1), set_where_row(2, "Jane", 2)]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "on_conflict_where")]
struct ConflictWhere {
    #[column(primary_key)]
    id: i32,
    name: String,
    version: i32,
}

fn conflict_where_row(id: i32, name: &str, version: i32) -> ConflictWhere {
    ConflictWhere {
        id,
        name: name.to_owned(),
        version,
    }
}

// integration-tests/tests/pg/common-pt1.ts:1612
// Drizzle's deprecated `where` renders where `setWhere` does, so it ports
// to `set_where` (decision #41).
#[tokio::test]
async fn insert_with_on_conflict_do_update_and_where() {
    let db = connect(&format!(
        "create temporary table on_conflict_where {CREATE_VERSIONED}"
    ))
    .await;
    let table = on_conflict_where;
    db.insert(table)
        .values(&[
            conflict_where_row(1, "John", 1),
            conflict_where_row(2, "Jane", 2),
        ])
        .await
        .unwrap();

    db.insert(table)
        .values(&[
            conflict_where_row(1, "John1", 3),
            conflict_where_row(2, "Jane1", 3),
        ])
        .on_conflict_do_update(
            DoUpdate::target(table.id)
                .set(table.name, "Updated")
                .set_where(eq(table.version, 1)),
        )
        .await
        .unwrap();

    let res = db
        .select(())
        .from(table)
        .order_by(table.id)
        .all()
        .await
        .unwrap();
    assert_eq!(
        res,
        [
            conflict_where_row(1, "Updated", 1),
            conflict_where_row(2, "Jane", 2),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "on_conflict_returning")]
struct ConflictReturning {
    #[column(primary_key)]
    id: i32,
    name: String,
    version: i32,
}

fn returning_row(id: i32, name: &str, version: i32) -> ConflictReturning {
    ConflictReturning {
        id,
        name: name.to_owned(),
        version,
    }
}

// integration-tests/tests/pg/common-pt1.ts:1647
#[tokio::test]
async fn insert_with_on_conflict_returning() {
    let db = connect(&format!(
        "create temporary table on_conflict_returning {CREATE_VERSIONED}"
    ))
    .await;
    let table = on_conflict_returning;
    db.insert(table)
        .values(&[returning_row(1, "John", 1), returning_row(2, "Jane", 2)])
        .await
        .unwrap();

    let skipped = db
        .insert(table)
        .values(&returning_row(1, "Skipped", 3))
        .on_conflict_do_nothing(DoNothing::any())
        .returning()
        .await
        .unwrap();
    assert_eq!(skipped, []);

    let updated = db
        .insert(table)
        .values(&returning_row(1, "Updated", 3))
        .on_conflict_do_update(DoUpdate::target(table.id).set(table.name, "Updated"))
        .returning_columns((table.id, table.name))
        .await
        .unwrap();
    assert_eq!(updated, [(1, "Updated".to_owned())]);

    let filtered = db
        .insert(table)
        .values(&returning_row(2, "Filtered", 3))
        .on_conflict_do_update(
            DoUpdate::target(table.id)
                .set(table.name, "Filtered")
                .set_where(eq(table.version, 1)),
        )
        .returning()
        .await
        .unwrap();
    assert_eq!(filtered, []);

    let inserted = db
        .insert(table)
        .values(&returning_row(3, "Inserted", 3))
        .on_conflict_do_nothing(DoNothing::any())
        .returning_columns((table.id,))
        .await
        .unwrap();
    assert_eq!(inserted, [(3,)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "on_conflict_excluded")]
struct Excluded {
    #[column(primary_key)]
    id: i32,
    name: String,
    version: i32,
}

fn excluded_row(id: i32, name: &str, version: i32) -> Excluded {
    Excluded {
        id,
        name: name.to_owned(),
        version,
    }
}

// integration-tests/tests/pg/common-pt1.ts:1683
#[tokio::test]
async fn insert_with_on_conflict_do_update_and_excluded() {
    let db = connect(&format!(
        "create temporary table on_conflict_excluded {CREATE_VERSIONED}"
    ))
    .await;
    let table = on_conflict_excluded;
    db.insert(table)
        .values(&[excluded_row(1, "John", 1), excluded_row(2, "Jane", 2)])
        .await
        .unwrap();

    db.insert(table)
        .values(&[excluded_row(1, "John1", 3), excluded_row(3, "Bruce", 3)])
        .on_conflict_do_update(DoUpdate::target(table.id).set(table.name, excluded(table.name)))
        .await
        .unwrap();

    let result = db
        .select(())
        .from(table)
        .order_by(table.id)
        .all()
        .await
        .unwrap();
    assert_eq!(
        result,
        [
            excluded_row(1, "John1", 1),
            excluded_row(2, "Jane", 2),
            excluded_row(3, "Bruce", 3),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "cities_51", ident = cities_51)]
struct City51 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users2_51", ident = users2_51)]
struct User51 {
    #[column(primary_key)]
    id: i32,
    name: String,
    city_id: Option<i32>,
}

// integration-tests/tests/pg/common-pt1.ts:1707
#[tokio::test]
async fn left_join_flat_object_fields() {
    let db = connect(
        "create temporary table cities_51 (id serial primary key, name text not null);
        create temporary table users2_51 (
            id serial primary key,
            name text not null,
            city_id integer references cities_51(id)
        );",
    )
    .await;
    let city = |name| PartialRow::new(cities_51).set(cities_51.name, name);
    let cities = db
        .insert(cities_51)
        .values(&[city("Paris"), city("London")])
        .returning_columns((cities_51.id,))
        .await
        .unwrap();
    let (city_id,) = cities[0];
    db.insert(users2_51)
        .values(&[
            PartialRow::new(users2_51)
                .set(users2_51.name, "John")
                .set(users2_51.city_id, Some(city_id)),
            PartialRow::new(users2_51).set(users2_51.name, "Jane"),
        ])
        .await
        .unwrap();

    // Drizzle relies on the insertion order, and `order_by` makes it certain.
    let res = db
        .select((users2_51.id, users2_51.name, cities_51.id, cities_51.name))
        .from(users2_51)
        .left_join(cities_51, eq(users2_51.city_id, cities_51.id))
        .order_by(users2_51.id)
        .all()
        .await
        .unwrap();

    assert_eq!(
        res,
        [
            (
                1,
                "John".to_owned(),
                Some(city_id),
                Some("Paris".to_owned())
            ),
            (2, "Jane".to_owned(), None, None),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "cities_52", ident = cities_52)]
struct City52 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users2_52", ident = users2_52)]
struct User52 {
    #[column(primary_key)]
    id: i32,
    name: String,
    city_id: Option<i32>,
}

// integration-tests/tests/pg/common-pt1.ts:1745
#[tokio::test]
async fn left_join_grouped_fields() {
    let db = connect(
        "create temporary table cities_52 (id serial primary key, name text not null);
        create temporary table users2_52 (
            id serial primary key,
            name text not null,
            city_id integer references cities_52(id)
        );
        insert into cities_52 (name) values ('Paris'), ('London');
        insert into users2_52 (name, city_id) values ('John', 1), ('Jane', null);",
    )
    .await;

    // Drizzle relies on the insertion order, and `order_by` makes it certain.
    let res = db
        .select((
            users2_52.id,
            (users2_52.name, sql!(String, "upper({})", users2_52.name)),
            (
                cities_52.id,
                cities_52.name,
                sql!(String, "upper({})", cities_52.name),
            ),
        ))
        .from(users2_52)
        .left_join(cities_52, eq(users2_52.city_id, cities_52.id))
        .order_by(users2_52.id)
        .all()
        .await
        .unwrap();

    assert_eq!(
        res,
        [
            (
                1,
                ("John".to_owned(), "JOHN".to_owned()),
                Some((1, "Paris".to_owned(), "PARIS".to_owned())),
            ),
            (2, ("Jane".to_owned(), "JANE".to_owned()), None),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "cities_53", ident = cities_53)]
struct City53 {
    #[column(primary_key)]
    id: i32,
    name: String,
    state: Option<String>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users2_53", ident = users2_53)]
struct User53 {
    #[column(primary_key)]
    id: i32,
    name: String,
    city_id: Option<i32>,
}

// integration-tests/tests/pg/common-pt1.ts:1797
#[tokio::test]
async fn left_join_all_fields() {
    let db = connect(
        "create temporary table cities_53 (
            id serial primary key,
            name text not null,
            state text
        );
        create temporary table users2_53 (
            id serial primary key,
            name text not null,
            city_id integer references cities_53(id)
        );",
    )
    .await;
    let city = |name| PartialRow::new(cities_53).set(cities_53.name, name);
    let cities = db
        .insert(cities_53)
        .values(&[city("Paris"), city("London")])
        .returning_columns((cities_53.id,))
        .await
        .unwrap();
    let (city_id,) = cities[0];
    db.insert(users2_53)
        .values(&[
            PartialRow::new(users2_53)
                .set(users2_53.name, "John")
                .set(users2_53.city_id, Some(city_id)),
            PartialRow::new(users2_53).set(users2_53.name, "Jane"),
        ])
        .await
        .unwrap();

    // Drizzle relies on the insertion order. `order_by` makes it certain.
    let res = db
        .select(())
        .from(users2_53)
        .left_join(cities_53, eq(users2_53.city_id, cities_53.id))
        .order_by(users2_53.id)
        .all()
        .await
        .unwrap();

    assert_eq!(
        res,
        [
            (
                User53 {
                    id: 1,
                    name: "John".to_owned(),
                    city_id: Some(city_id),
                },
                Some(City53 {
                    id: city_id,
                    name: "Paris".to_owned(),
                    state: None,
                }),
            ),
            (
                User53 {
                    id: 2,
                    name: "Jane".to_owned(),
                    city_id: None,
                },
                None,
            ),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "nullify1_users", ident = nullify1_users)]
struct Nullify1User {
    #[column(primary_key)]
    id: i32,
    name: String,
    bio: Option<String>,
    city: Option<String>,
}

// integration-tests/tests/pg/common-pt1.ts:1849
#[tokio::test]
async fn no_nullification_on_non_joined_tables_all_null_object() {
    let db = connect(
        "create temporary table nullify1_users (
            id serial primary key,
            name text not null,
            bio text,
            city text
        );
        insert into nullify1_users (name) values ('John');",
    )
    .await;

    let res = db
        .select((nullify1_users.id, (nullify1_users.bio, nullify1_users.city)))
        .from(nullify1_users)
        .all()
        .await
        .unwrap();

    assert_eq!(res, [(1, (None, None))]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "nullify2_cities", ident = nullify2_cities)]
struct Nullify2City {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "nullify2_users", ident = nullify2_users)]
struct Nullify2User {
    #[column(primary_key)]
    id: i32,
    name: String,
    bio: Option<String>,
    city_id: Option<i32>,
}

// integration-tests/tests/pg/common-pt1.ts:1868
#[tokio::test]
async fn cross_table_group_never_nullified() {
    let db = connect(
        "create temporary table nullify2_cities (id serial primary key, name text not null);
        create temporary table nullify2_users (
            id serial primary key,
            name text not null,
            bio text,
            city_id integer references nullify2_cities(id)
        );
        insert into nullify2_cities (name) values ('Paris');
        insert into nullify2_users (name, city_id) values ('John', 1), ('Jane', null);",
    )
    .await;
    let res = db
        .select((
            nullify2_users.id,
            (
                nullify2_users.name,
                nullify2_cities.id,
                nullify2_cities.name,
            ),
        ))
        .from(nullify2_users)
        .left_join(
            nullify2_cities,
            eq(nullify2_users.city_id, nullify2_cities.id),
        )
        .order_by(nullify2_users.id)
        .all()
        .await
        .unwrap();

    assert_eq!(
        res,
        [
            (1, ("John".to_owned(), Some(1), Some("Paris".to_owned()))),
            (2, ("Jane".to_owned(), None, None)),
        ]
    );

    let only_joined_side_not_null = db
        .select((nullify2_users.id, (nullify2_users.bio, nullify2_cities.id)))
        .from(nullify2_users)
        .left_join(
            nullify2_cities,
            eq(nullify2_users.city_id, nullify2_cities.id),
        )
        .order_by(nullify2_users.id)
        .all()
        .await
        .unwrap();

    assert_eq!(
        only_joined_side_not_null,
        [(1, (None, Some(1))), (2, (None, None))]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "nullify3_cities", ident = nullify3_cities)]
struct Nullify3City {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "nullify3_users", ident = nullify3_users)]
struct Nullify3User {
    #[column(primary_key)]
    id: i32,
    name: String,
    city_id: Option<i32>,
}

// integration-tests/tests/pg/common-pt1.ts:1912
#[tokio::test]
async fn sql_field_groups_are_never_nullified() {
    let db = connect(
        "create temporary table nullify3_cities (id serial primary key, name text not null);
        create temporary table nullify3_users (
            id serial primary key,
            name text not null,
            city_id integer references nullify3_cities(id)
        );
        insert into nullify3_cities (name) values ('Paris');
        insert into nullify3_users (name, city_id) values ('John', 1), ('Jane', null);",
    )
    .await;

    let res = db
        .select((
            nullify3_users.id,
            (
                sql!(String, "upper({})", nullify3_users.name),
                sql!(Option<String>, "upper({})", nullify3_cities.name),
            ),
        ))
        .from(nullify3_users)
        .left_join(
            nullify3_cities,
            eq(nullify3_users.city_id, nullify3_cities.id),
        )
        .order_by(nullify3_users.id)
        .all()
        .await
        .unwrap();

    assert_eq!(
        res,
        [
            (1, ("JOHN".to_owned(), Some("PARIS".to_owned()))),
            (2, ("JANE".to_owned(), None)),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "nullify4_cities", ident = nullify4_cities)]
struct Nullify4City {
    #[column(primary_key)]
    id: i32,
    name: String,
    state: Option<String>,
    zip: Option<String>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "nullify4_users", ident = nullify4_users)]
struct Nullify4User {
    #[column(primary_key)]
    id: i32,
    name: String,
    city_id: Option<i32>,
}

// integration-tests/tests/pg/common-pt1.ts:1947
#[tokio::test]
async fn nullify_all_null_group_from_nullable_join() {
    let db = connect(
        "create temporary table nullify4_cities (
            id serial primary key,
            name text not null,
            state text,
            zip text
        );
        create temporary table nullify4_users (
            id serial primary key,
            name text not null,
            city_id integer references nullify4_cities(id)
        );
        insert into nullify4_cities (name, state, zip)
            values ('Paris', 'IDF', '75'), ('London', null, null);
        insert into nullify4_users (name, city_id) values ('John', 1), ('Jane', 2), ('Jack', null);",
    )
    .await;

    let res = db
        .select((
            nullify4_users.name,
            (nullify4_cities.state, nullify4_cities.zip),
        ))
        .from(nullify4_users)
        .left_join(
            nullify4_cities,
            eq(nullify4_users.city_id, nullify4_cities.id),
        )
        .order_by(nullify4_users.id)
        .all()
        .await
        .unwrap();

    assert_eq!(
        res,
        [
            (
                "John".to_owned(),
                Some((Some("IDF".to_owned()), Some("75".to_owned()))),
            ),
            ("Jane".to_owned(), None),
            ("Jack".to_owned(), None),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "nullify5_cities", ident = nullify5_cities)]
struct Nullify5City {
    #[column(primary_key)]
    id: i32,
    name: String,
    state: Option<String>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "nullify5_users", ident = nullify5_users)]
struct Nullify5User {
    #[column(primary_key)]
    id: i32,
    name: String,
    city_id: Option<i32>,
}

// integration-tests/tests/pg/common-pt1.ts:1983
#[tokio::test]
async fn dont_disregard_added_sql_field_during_join_nullification() {
    let db = connect(
        "create temporary table nullify5_cities (
            id serial primary key,
            name text not null,
            state text
        );
        create temporary table nullify5_users (
            id serial primary key,
            name text not null,
            city_id integer references nullify5_cities(id)
        );
        insert into nullify5_cities (name, state) values ('Paris', 'IDF'), ('London', null);
        insert into nullify5_users (name, city_id) values ('John', 1), ('Jane', 2);",
    )
    .await;

    let res = db
        .select((
            nullify5_users.name,
            (
                nullify5_cities.state,
                sql!(String, "upper({})", nullify5_cities.name),
            ),
        ))
        .from(nullify5_users)
        .left_join(
            nullify5_cities,
            eq(nullify5_users.city_id, nullify5_cities.id),
        )
        .order_by(nullify5_users.id)
        .all()
        .await
        .unwrap();

    assert_eq!(
        res,
        [
            (
                "John".to_owned(),
                Some((Some("IDF".to_owned()), "PARIS".to_owned())),
            ),
            ("Jane".to_owned(), Some((None, "LONDON".to_owned()))),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "course_categories_54", ident = course_categories_54)]
struct CourseCategory54 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "courses_54", ident = courses_54)]
struct Course54 {
    #[column(primary_key)]
    id: i32,
    name: String,
    category_id: Option<i32>,
}

#[expect(dead_code, reason = "the test reads one column of the subquery")]
#[derive(Table)]
#[table(subquery, name = "sq2")]
struct CategoryTotal {
    category_id: i32,
    category: String,
    total: i64,
}

// integration-tests/tests/pg/common-pt1.ts:2204
#[tokio::test]
async fn join_subquery() {
    let db = connect(
        "create temporary table course_categories_54 (
            id serial primary key,
            name text not null
        );
        create temporary table courses_54 (
            id serial primary key,
            name text not null,
            category_id integer references course_categories_54(id)
        );",
    )
    .await;
    let categories = course_categories_54;
    let courses = courses_54;

    let category_rows = ["Category 1", "Category 2", "Category 3", "Category 4"]
        .map(|name| PartialRow::new(categories).set(categories.name, name));
    db.insert(categories).values(&category_rows).await.unwrap();
    let course_rows = [
        ("Development", 2),
        ("IT & Software", 3),
        ("Marketing", 4),
        ("Design", 1),
    ]
    .map(|(name, category_id)| {
        PartialRow::new(courses)
            .set(courses.name, name)
            .set(courses.category_id, Some(category_id))
    });
    db.insert(courses).values(&course_rows).await.unwrap();

    let category_totals = db
        .select((
            categories.id.as_("category_id"),
            categories.name.as_("category"),
            sql!(i64, "count({})", categories.id),
        ))
        .from(categories)
        .group_by((categories.id, categories.name))
        .as_(sq2);
    let res = db
        .select((courses.name, sq2.category_id))
        .from(courses)
        .left_join(category_totals, eq(courses.category_id, sq2.category_id))
        .order_by(courses.name)
        .all()
        .await
        .unwrap();

    assert_eq!(
        res,
        [
            ("Design".to_owned(), Some(1)),
            ("Development".to_owned(), Some(2)),
            ("IT & Software".to_owned(), Some(3)),
            ("Marketing".to_owned(), Some(4)),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "orders_55", ident = orders_55)]
struct Order55 {
    region: String,
    product: String,
    amount: i32,
    quantity: i32,
}

#[expect(dead_code, reason = "the test reads its columns, not its rows")]
#[derive(Table)]
#[table(subquery, name = "regional_sales")]
struct RegionalSales {
    region: String,
    total_sales: i64,
}

#[expect(dead_code, reason = "the test reads its column, not its rows")]
#[derive(Table)]
#[table(subquery, name = "top_regions")]
struct TopRegion {
    region: String,
}

/// Region, product, amount and quantity of the orders in the `with ..` tests.
const ORDERS_WITH: &str = "
    ('Europe', 'A', 10, 1), ('Europe', 'A', 20, 2), ('Europe', 'B', 20, 2), ('Europe', 'B', 30, 3),
    ('US', 'A', 30, 3), ('US', 'A', 40, 4), ('US', 'B', 40, 4), ('US', 'B', 50, 5)";

// integration-tests/tests/pg/common-pt1.ts:2263
#[tokio::test]
async fn with_select() {
    let db = connect(&format!(
        "create temporary table orders_55 (
            region text not null,
            product text not null,
            amount integer not null,
            quantity integer not null
        );
        insert into orders_55 (region, product, amount, quantity) values {ORDERS_WITH};"
    ))
    .await;
    let orders = orders_55;

    let sales = db
        .select((
            orders.region,
            sql!(i64, "sum({})", orders.amount).as_("total_sales"),
        ))
        .from(orders)
        .group_by(orders.region)
        .as_cte(regional_sales);
    let tenth = sql!(
        "(select sum({})/10 from {})",
        regional_sales.total_sales,
        cte(regional_sales)
    );
    let top = db
        .select((regional_sales.region,))
        .from(cte(regional_sales))
        .where_(gt(regional_sales.total_sales, tenth))
        .as_cte(top_regions);
    let ctes = db.with([sales, top]);
    let is_top = || {
        let regions = db.select((top_regions.region,)).from(cte(top_regions));
        in_array(orders_55.region, regions)
    };
    let units = || sql!(i32, "sum({})::int", orders_55.quantity);
    let sales_of = || sql!(i32, "sum({})::int", orders_55.amount);

    let result1 = ctes
        .clone()
        .select((orders.region, orders.product, units(), sales_of()))
        .from(orders)
        .where_(is_top())
        .group_by((orders.region, orders.product))
        .order_by((orders.region, orders.product))
        .all()
        .await
        .unwrap();
    let result2 = ctes
        .clone()
        .select_distinct((orders.region, orders.product, units(), sales_of()))
        .from(orders)
        .where_(is_top())
        .group_by((orders.region, orders.product))
        .order_by((orders.region, orders.product))
        .all()
        .await
        .unwrap();
    let result3 = ctes
        .select((orders.region, units(), sales_of()))
        .from(orders)
        .distinct_on(orders.region)
        .where_(is_top())
        .group_by(orders.region)
        .order_by(orders.region)
        .all()
        .await
        .unwrap();

    let row = |region: &str, product: &str, units, sales| {
        (region.to_owned(), product.to_owned(), units, sales)
    };
    assert_eq!(
        result1,
        [
            row("Europe", "A", 3, 30),
            row("Europe", "B", 5, 50),
            row("US", "A", 7, 70),
            row("US", "B", 9, 90),
        ]
    );
    assert_eq!(result2, result1);
    assert_eq!(
        result3,
        [("Europe".to_owned(), 8, 80), ("US".to_owned(), 16, 160)]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "products_56", ident = products_56)]
struct Product56 {
    #[column(primary_key)]
    id: i32,
    price: Numeric,
    cheap: bool,
}

#[expect(dead_code, reason = "the test reads the CTE with `select *`")]
#[derive(Table)]
#[table(subquery, name = "average_price")]
struct AveragePrice {
    value: Numeric,
}

// integration-tests/tests/pg/common-pt1.ts:2389
#[tokio::test]
async fn with_update() {
    let db = connect(
        "create temporary table products_56 (
            id serial primary key,
            price numeric not null,
            cheap boolean not null default false
        );
        insert into products_56 (price) values (10.99), (25.85), (32.99), (2.50), (4.59);",
    )
    .await;
    let products = products_56;

    let average = db
        .select((sql!(Numeric, "avg({})", products.price).as_("value"),))
        .from(products)
        .as_cte(average_price);
    let result = db
        .with([average])
        .update(products)
        .set(products.cheap, true)
        .where_(lt(
            products.price,
            sql!("(select * from {})", cte(average_price)),
        ))
        .returning_columns((products.id,))
        .await
        .unwrap();

    assert_eq!(result, [(1,), (4,), (5,)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_57", ident = users_57)]
struct User57 {
    username: String,
    admin: bool,
}

#[expect(dead_code, reason = "the test reads the CTE with `select *`")]
#[derive(Table)]
#[table(subquery, name = "user_count")]
struct UserCount {
    value: i64,
}

// integration-tests/tests/pg/common-pt1.ts:2434
#[tokio::test]
async fn with_insert() {
    let db = connect(
        "create temporary table users_57 (
            username text not null,
            admin boolean not null default false
        );",
    )
    .await;

    let counted = db
        .select((sql!(i64, "count(*)").as_("value"),))
        .from(users_57)
        .as_cte(user_count);
    let first_is_admin = sql!("((select * from {}) = 0)", cte(user_count));
    let row = PartialRow::new(users_57)
        .set(users_57.username, "user1")
        .set(users_57.admin, first_is_admin);
    let result = db
        .with([counted])
        .insert(users_57)
        .values(&row)
        .returning_columns((users_57.admin,))
        .await
        .unwrap();

    assert_eq!(result, [(true,)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "orders_58", ident = orders_58)]
struct Order58 {
    #[column(primary_key)]
    id: i32,
    region: String,
    product: String,
    amount: i32,
    quantity: i32,
}

#[expect(dead_code, reason = "the test reads the CTE with `select *`")]
#[derive(Table)]
#[table(subquery, name = "average_amount")]
struct AverageAmount {
    value: Numeric,
}

// integration-tests/tests/pg/common-pt1.ts:2465
#[tokio::test]
async fn with_delete() {
    let db = connect(&format!(
        "create temporary table orders_58 (
            id serial primary key,
            region text not null,
            product text not null,
            amount integer not null,
            quantity integer not null
        );
        insert into orders_58 (region, product, amount, quantity) values {ORDERS_WITH};"
    ))
    .await;
    let orders = orders_58;

    let average = db
        .select((sql!(Numeric, "avg({})", orders.amount).as_("value"),))
        .from(orders)
        .as_cte(average_amount);
    let result = db
        .with([average])
        .delete(orders)
        .where_(gt(
            orders.amount,
            sql!("(select * from {})", cte(average_amount)),
        ))
        .returning_columns((orders.id,))
        .await
        .unwrap();

    assert_eq!(result, [(6,), (7,), (8,)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users2_59", ident = users2_59)]
struct Users2_59 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[expect(dead_code, reason = "the test reads its column, not its rows")]
#[derive(Table)]
#[table(subquery, name = "sq")]
struct ModifiedName {
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:2512
#[tokio::test]
async fn select_from_subquery_sql() {
    let db =
        connect("create temporary table users2_59 (id serial primary key, name text not null);")
            .await;
    let rows = ["John", "Jane"].map(|name| PartialRow::new(users2_59).set(users2_59.name, name));
    db.insert(users2_59).values(&rows).await.unwrap();

    let modified = db
        .select((sql!(String, "{} || ' modified'", users2_59.name).as_("name"),))
        .from(users2_59)
        .as_(sq);
    let res = db.select((sq.name,)).from(modified).all().await.unwrap();

    assert_eq!(
        res,
        [("John modified".to_owned(),), ("Jane modified".to_owned(),)]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_62", ident = users_62)]
struct User62 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

// integration-tests/tests/pg/common-pt1.ts:2532
#[tokio::test]
async fn select_count() {
    let db = connect(
        "create temporary table users_62 (id serial primary key, name text not null);
        insert into users_62 (name) values ('John'), ('Jane');",
    )
    .await;

    let res = db
        .select((sql!(i32, "count(*)::int"),))
        .from(users_62)
        .all()
        .await
        .unwrap();

    assert_eq!(res, [(2,)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users_63", ident = users_63)]
struct User63 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

/// Drizzle's own `count` in the test, an `sql` with `.mapWith(Number)`.
fn count_of<S>(value: Expr<i64, S>) -> Expr<i64, S> {
    sql!("count({})", value)
}

// integration-tests/tests/pg/common-pt1.ts:2547
#[tokio::test]
async fn select_count_with_custom_mapper() {
    let db = connect(
        "create temporary table users_63 (id serial primary key, name text not null);
        insert into users_63 (name) values ('John'), ('Jane');",
    )
    .await;

    let res = db
        .select((count_of(sql!("*")),))
        .from(users_63)
        .all()
        .await
        .unwrap();

    assert_eq!(res, [(2,)]);
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "sal_emp_65", ident = sal_emp_65)]
struct SalEmp65 {
    name: String,
    pay_by_quarter: Vec<i32>,
    schedule: Vec<Vec<String>>,
}

// integration-tests/tests/pg/common-pt1.ts:2596
#[tokio::test]
async fn array_types() {
    let db = connect(
        "create temporary table sal_emp_65 (
            name text not null,
            pay_by_quarter integer[] not null,
            schedule text[][] not null
        );",
    )
    .await;
    let strings = |values: [&str; 2]| values.map(str::to_owned).to_vec();
    let values = [
        SalEmp65 {
            name: "John".to_owned(),
            pay_by_quarter: vec![10000, 10000, 10000, 10000],
            schedule: vec![
                strings(["meeting", "lunch"]),
                strings(["training", "presentation"]),
            ],
        },
        SalEmp65 {
            name: "Carol".to_owned(),
            pay_by_quarter: vec![20000, 25000, 25000, 25000],
            schedule: vec![
                strings(["breakfast", "consulting"]),
                strings(["meeting", "lunch"]),
            ],
        },
    ];

    db.insert(sal_emp_65).values(&values).await.unwrap();

    let res = db.select(()).from(sal_emp_65).all().await.unwrap();
    assert_eq!(res, values);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "cities_85", ident = cities_85)]
struct City85 {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users2_85", ident = users2_85)]
struct User85 {
    #[column(primary_key)]
    id: i32,
    name: String,
    city_id: i32,
}

// integration-tests/tests/pg/common-pt1.ts:2625
// Drizzle names the two expressions in the list and reads them back in the
// other clauses. Here a closure repeats the expression.
#[tokio::test]
async fn having() {
    let db = connect(
        "create temporary table cities_85 (id serial primary key, name text not null);
        create temporary table users2_85 (
            id serial primary key,
            name text not null,
            city_id integer not null
        );
        insert into cities_85 (name) values ('London'), ('Paris'), ('New York');
        insert into users2_85 (name, city_id) values ('John', 1), ('Jane', 1), ('Jack', 2);",
    )
    .await;
    let name = || sql!(String, "upper({})", cities_85.name);
    let users_count = || sql!(i32, "count({})::int", users2_85.id);

    let result = db
        .select((cities_85.id, name(), users_count()))
        .from(cities_85)
        .left_join(users2_85, eq(users2_85.city_id, cities_85.id))
        .where_(sql!("length({}) >= 3", name()))
        .group_by(cities_85.id)
        .having(sql!("{} > 0", users_count()))
        .order_by(name())
        .all()
        .await
        .unwrap();

    assert_eq!(
        result,
        [(1, "LONDON".to_owned(), 2), (2, "PARIS".to_owned(), 1)]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "example")]
struct Example {
    #[column(primary_key)]
    id: uuid::Uuid,
    meta: serde_json::Value,
    #[column(name = "meta_2")]
    meta2: serde_json::Value,
}

// integration-tests/tests/pg/common-pt1.ts:2674
#[tokio::test]
async fn issue_5485() {
    let db = connect(
        "create temporary table example (
            id uuid primary key default gen_random_uuid(),
            meta jsonb not null,
            meta_2 jsonb not null
        );",
    )
    .await;

    let row = PartialRow::new(example)
        .set(example.meta, json!("0.1"))
        .set(example.meta2, json!(0.1));
    db.insert(example).values(&row).await.unwrap();

    let result = db
        .select((example.meta, example.meta2))
        .from(example)
        .all()
        .await
        .unwrap();
    assert_eq!(result, [(json!("0.1"), json!(0.1))]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "table", ident = issue_4518_table)]
struct Issue4518 {
    column: Option<serde_json::Value>,
    column2: Option<serde_json::Value>,
}

// integration-tests/tests/pg/common-pt1.ts:2778
#[tokio::test]
async fn issue_4518() {
    let db = connect(r#"create temporary table "table" ("column" jsonb, column2 jsonb);"#).await;
    let row = Issue4518 {
        column: Some(json!("2")),
        column2: Some(json!(2)),
    };

    db.insert(issue_4518_table).values(&row).await.unwrap();

    let res = db.select(()).from(issue_4518_table).all().await.unwrap();
    assert_eq!(res, [row]);
}

/// Drizzle's `jsonDbType`, a custom type over `jsonb`. Its `toDriver`
/// returns `sql`${..}::jsonb``. Here the value is `Value::Json`, which the
/// driver sends as `jsonb` without a cast (decision #57).
#[derive(Debug, Clone, PartialEq)]
struct PropTypes(serde_json::Map<String, serde_json::Value>);

impl IntoValue for PropTypes {
    fn into_value(self) -> Value {
        Value::Json(serde_json::Value::Object(self.0).to_string())
    }
}

impl FromValue for PropTypes {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        match value {
            ValueRef::Json(text) => serde_json::from_str(text)
                .map(PropTypes)
                .map_err(|error| FromValueError::Invalid(error.to_string())),
            other => Err(FromValueError::wrong_type("json", other)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "table", ident = issue_1504_table)]
struct Issue1504 {
    column: Option<PropTypes>,
}

// integration-tests/tests/pg/common-pt1.ts:2976
#[tokio::test]
async fn issue_no1504() {
    let db = connect(r#"create temporary table "table" ("column" jsonb);"#).await;
    let mut props = serde_json::Map::new();
    props.insert("hello".to_owned(), json!("world"));
    let row = Issue1504 {
        column: Some(PropTypes(props)),
    };

    db.insert(issue_1504_table).values(&row).await.unwrap();

    let res = db
        .select((sql!(String, "{} ->> 'hello'", issue_1504_table.column),))
        .from(issue_1504_table)
        .all()
        .await
        .unwrap();
    assert_eq!(res, [("world".to_owned(),)]);

    let rows = db.select(()).from(issue_1504_table).all().await.unwrap();
    assert_eq!(rows, [row]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "table", ident = issue_1117_table)]
struct Issue1117 {
    #[column(name = "jsonData")]
    json_data: Option<serde_json::Value>,
}

#[derive(Placeholders)]
struct JsonData {
    json_data: Option<serde_json::Value>,
}

// integration-tests/tests/pg/common-pt1.ts:3006
#[tokio::test]
async fn issue_no_1117() {
    let db = connect(r#"create temporary table "table" ("jsonData" json);"#).await;
    let table = issue_1117_table;

    let row = PartialRow::new(table).set(table.json_data, JsonData::placeholders().json_data);
    let save_data = db.insert(table).values(&row).prepare();
    let data = json!({ "some": "data" });
    let data_as_text = json!(data.to_string());
    for value in [&data, &data_as_text] {
        let json_data = Some(value.clone());
        save_data
            .execute(&db, JsonData { json_data })
            .await
            .unwrap();
    }

    let result = db.select(()).from(table).all().await.unwrap();
    let row = |value| Issue1117 {
        json_data: Some(value),
    };
    assert_eq!(result, [row(data), row(data_as_text)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "column_selection_select_src")]
struct ColumnSelectionSrc {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "column_selection_select_dst")]
struct ColumnSelectionDst {
    #[column(sql_type = "serial", primary_key)]
    id: i32,
    name: String,
    #[column(default = false)]
    verified: bool,
}

// integration-tests/tests/pg/common-pt1.ts:712
#[tokio::test]
async fn insert_with_explicit_column_list_select() {
    let db = connect(
        "create temporary table column_selection_select_src (
            id integer primary key,
            name text not null
        );
        create temporary table column_selection_select_dst (
            id serial primary key,
            name text not null,
            verified boolean not null default false
        );",
    )
    .await;
    let (src, dst) = (column_selection_select_src, column_selection_select_dst);
    let source = |id, name: &str| ColumnSelectionSrc {
        id,
        name: name.to_owned(),
    };
    db.insert(src)
        .values(&[source(1, "John"), source(2, "Jane")])
        .await
        .unwrap();

    db.insert(dst)
        .columns((dst.name,))
        .select(db.select((src.name,)).from(src).order_by(src.id))
        .await
        .unwrap();

    let result = db
        .select(())
        .from(dst)
        .order_by(dst.id)
        .all()
        .await
        .unwrap();
    let user = |id, name: &str| ColumnSelectionDst {
        id,
        name: name.to_owned(),
        verified: false,
    };
    assert_eq!(result, [user(1, "John"), user(2, "Jane")]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "expr_concat_substring")]
struct ExprConcatSubstring {
    #[column(primary_key)]
    id: i32,
    first: String,
    last: String,
}

#[derive(Placeholders)]
struct ConcatSubstring {
    suffix: String,
    from: i32,
    count: i32,
    pattern: String,
    similar: String,
    escape: String,
}

// integration-tests/tests/pg/common-pt1.ts:3037. A list holds at most 12 fields,
// so the 13 of Drizzle's are in groups.
#[tokio::test]
async fn concat_substring_expressions() {
    let db = connect(
        "create temporary table expr_concat_substring (
            id integer primary key,
            first text not null,
            last text not null
        );",
    )
    .await;
    let users = expr_concat_substring;
    let user = |id, first: &str, last: &str| ExprConcatSubstring {
        id,
        first: first.to_owned(),
        last: last.to_owned(),
    };
    db.insert(users)
        .values(&[user(1, "Johnathan", "Doe"), user(2, "Jane", "Roe")])
        .await
        .unwrap();

    let result = db
        .select((
            (
                concat(users.first, "!"),
                concat(users.first, users.last),
                concat(users.first, sql!("'.'")),
            ),
            (
                substring_from(users.first, 3),
                substring_for(users.first, 2),
                substring_from_for(users.first, 2, 3),
                substring_from(users.first, sql!("{} * 1.5", users.id)),
                substring_for(users.first, users.id),
                substring_from_for(users.first, sql!("{} * 1.5", users.id), users.id),
            ),
            (
                substring_from_pattern(users.first, "a(.)"),
                substring_similar(users.first, r##"%#"J_#"%"##, "#"),
                substring_from_pattern(users.first, sql!("'a' || '(.)'")),
                substring_similar(users.first, sql!(r##"'%#"J' || '_#"%'"##), sql!("'#'")),
            ),
        ))
        .from(users)
        .order_by(users.id)
        .all()
        .await
        .unwrap();

    let text = str::to_owned;
    let found = |value: &str| Some(value.to_owned());
    assert_eq!(
        result,
        [
            (
                (text("Johnathan!"), text("JohnathanDoe"), text("Johnathan.")),
                (
                    text("hnathan"),
                    text("Jo"),
                    text("ohn"),
                    text("ohnathan"),
                    text("J"),
                    text("o"),
                ),
                (found("t"), found("Jo"), found("t"), found("Jo")),
            ),
            (
                (text("Jane!"), text("JaneRoe"), text("Jane.")),
                (
                    text("ne"),
                    text("Ja"),
                    text("ane"),
                    text("ne"),
                    text("Ja"),
                    text("ne"),
                ),
                (found("n"), found("Ja"), found("n"), found("Ja")),
            ),
        ]
    );

    let filtered = db
        .select((users.id,))
        .from(users)
        .where_(and([
            eq(concat(users.first, " Doe"), "Johnathan Doe"),
            eq(substring_from_for(users.first, 1, 4), "John"),
        ]))
        .all()
        .await
        .unwrap();
    assert_eq!(filtered, [(1,)]);

    let input = ConcatSubstring::placeholders();
    let prepared = db
        .select((
            concat(users.first, input.suffix),
            substring_from(users.first, input.from),
            substring_for(users.first, input.count),
            substring_from_for(users.first, input.from, input.count),
            substring_from_pattern(users.first, input.pattern),
            substring_similar(users.first, input.similar, input.escape),
        ))
        .from(users)
        .where_(eq(users.id, 1))
        .prepare();
    let values = ConcatSubstring {
        suffix: "!".to_owned(),
        from: 2,
        count: 3,
        pattern: "a(.)".to_owned(),
        similar: r##"%#"J_#"%"##.to_owned(),
        escape: "#".to_owned(),
    };
    assert_eq!(
        prepared.execute(&db, values).await.unwrap(),
        [(
            text("Johnathan!"),
            text("ohnathan"),
            text("Joh"),
            text("ohn"),
            found("t"),
            found("Jo"),
        )]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "column_selection")]
struct ColumnSelection {
    #[column(sql_type = "serial", primary_key)]
    id: i32,
    name: String,
    #[column(default = false)]
    verified: bool,
    note: Option<String>,
}

// integration-tests/tests/pg/common-pt1.ts:687
#[tokio::test]
async fn insert_with_explicit_column_list() {
    let db = connect(
        "create temporary table column_selection (
            id serial primary key,
            name text not null,
            verified boolean not null default false,
            note text
        );",
    )
    .await;

    db.insert(column_selection)
        .columns((column_selection.name,))
        .values([("John",), ("Jane",)])
        .await
        .unwrap();
    db.insert(column_selection)
        .columns((column_selection.name, column_selection.note))
        .values(("Jack", sql!("default")))
        .await
        .unwrap();
    db.insert(column_selection)
        .columns((column_selection.note, column_selection.name))
        .values((Some("hi".to_owned()), "Jill"))
        .await
        .unwrap();

    let result = db
        .select(())
        .from(column_selection)
        .order_by(column_selection.id)
        .all()
        .await
        .unwrap();
    let row = |id, name: &str, note: Option<&str>| ColumnSelection {
        id,
        name: name.to_owned(),
        verified: false,
        note: note.map(str::to_owned),
    };
    assert_eq!(
        result,
        [
            row(1, "John", None),
            row(2, "Jane", None),
            row(3, "Jack", None),
            row(4, "Jill", Some("hi")),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "column_selection_conflict")]
struct ColumnSelectionConflict {
    #[column(primary_key)]
    id: i32,
    name: String,
    note: Option<String>,
}

// integration-tests/tests/pg/common-pt1.ts:738
#[tokio::test]
async fn insert_with_explicit_column_list_on_conflict() {
    let db = connect(
        "create temporary table column_selection_conflict (
            id integer primary key,
            name text not null,
            note text
        );",
    )
    .await;
    let insert_with_id = || {
        db.insert(column_selection_conflict)
            .columns((column_selection_conflict.id, column_selection_conflict.name))
    };

    insert_with_id().values((1, "John")).await.unwrap();
    insert_with_id()
        .values((1, "Jane"))
        .on_conflict_do_update(
            DoUpdate::target(column_selection_conflict.id)
                .set(column_selection_conflict.name, "Updated"),
        )
        .await
        .unwrap();

    let result = db
        .select(())
        .from(column_selection_conflict)
        .all()
        .await
        .unwrap();
    assert_eq!(
        result,
        [ColumnSelectionConflict {
            id: 1,
            name: "Updated".to_owned(),
            note: None,
        }]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "dn_staff")]
struct DnStaff {
    #[column(primary_key)]
    user_id: i32,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "dn_people")]
struct DnPerson {
    #[column(primary_key)]
    id: i32,
    name: String,
    nick: Option<String>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "dn_ticket")]
struct DnTicket {
    #[column(primary_key)]
    id: i32,
    staff_id: Option<i32>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "dn_emp")]
struct DnEmp {
    #[column(primary_key)]
    id: i32,
    staff_id: Option<i32>,
}

/// Drizzle nests the two columns of the department as `dept`.
#[derive(Debug, PartialEq, Table)]
#[table(view, name = "dn_staff_view")]
struct DnStaffView {
    staff_id: i32,
    dept_id: Option<i32>,
    dept_name: Option<String>,
}

/// The rows of Drizzle's subquery `crew`, `dn_staff` left-joined with
/// `dn_people`.
#[derive(Debug, PartialEq, Table)]
#[table(subquery, name = "crew")]
struct Crew {
    user_id: i32,
    id: Option<i32>,
    name: Option<String>,
    nick: Option<String>,
}

/// The rows of Drizzle's subquery `crew_inner`.
#[derive(Debug, PartialEq, Table)]
#[table(subquery, name = "crew_inner")]
struct CrewInner {
    user_id: i32,
    id: i32,
    name: String,
    nick: Option<String>,
}

// integration-tests/tests/pg/common-pt1.ts:2192
#[tokio::test]
async fn mappers_deep_nullification() {
    let db = connect(
        "create temporary table dn_staff (user_id integer primary key);
        create temporary table dn_people (id integer primary key, name text not null, nick text);
        create temporary table dn_ticket (id serial primary key, staff_id integer);
        create temporary table dn_vstaff (id integer primary key, dept_id integer);
        create temporary table dn_dept (id integer primary key, name text not null);
        create temporary table dn_emp (id serial primary key, staff_id integer);
        create temporary view dn_staff_view as
            select dn_vstaff.id as staff_id, dn_dept.id as dept_id, dn_dept.name as dept_name
            from dn_vstaff left join dn_dept on dn_vstaff.dept_id = dn_dept.id;
        insert into dn_staff values (1), (2);
        insert into dn_people values (1, 'Ann', null), (2, 'Bob', 'b');
        insert into dn_ticket (staff_id) values (1), (2), (3);
        insert into dn_vstaff values (1, 1), (2, 1);
        insert into dn_dept values (1, 'Eng');
        insert into dn_emp (staff_id) values (1), (2), (3);",
    )
    .await;

    let crew_rows = db
        .select((
            dn_staff.user_id,
            dn_people.id,
            dn_people.name,
            dn_people.nick,
        ))
        .from(dn_staff)
        .left_join(dn_people, eq(dn_staff.user_id, dn_people.id));
    let subquery_join = db
        .select(())
        .from(dn_ticket)
        .left_join(crew_rows.as_(crew), eq(crew.user_id, dn_ticket.staff_id))
        .order_by(dn_ticket.id)
        .all()
        .await
        .unwrap();
    let ticket = |id| DnTicket {
        id,
        staff_id: Some(id),
    };
    let crew_row = |id, name: &str, nick: Option<&str>| Crew {
        user_id: id,
        id: Some(id),
        name: Some(name.to_owned()),
        nick: nick.map(str::to_owned),
    };
    assert_eq!(
        subquery_join,
        [
            (ticket(1), Some(crew_row(1, "Ann", None))),
            (ticket(2), Some(crew_row(2, "Bob", Some("b")))),
            (ticket(3), None),
        ]
    );

    let view_join = db
        .select(())
        .from(dn_emp)
        .left_join(dn_staff_view, eq(dn_staff_view.staff_id, dn_emp.staff_id))
        .order_by(dn_emp.id)
        .all()
        .await
        .unwrap();
    let employee = |id| DnEmp {
        id,
        staff_id: Some(id),
    };
    let staff_in_eng = |staff_id| DnStaffView {
        staff_id,
        dept_id: Some(1),
        dept_name: Some("Eng".to_owned()),
    };
    assert_eq!(
        view_join,
        [
            (employee(1), Some(staff_in_eng(1))),
            (employee(2), Some(staff_in_eng(2))),
            (employee(3), None),
        ]
    );

    let crew_inner_rows = db
        .select((
            dn_staff.user_id,
            dn_people.id,
            dn_people.name,
            dn_people.nick,
        ))
        .from(dn_staff)
        .inner_join(dn_people, eq(dn_staff.user_id, dn_people.id));
    let inner_fold = db
        .select((
            dn_ticket.id,
            (crew_inner.id, crew_inner.name, crew_inner.nick),
        ))
        .from(dn_ticket)
        .left_join(
            crew_inner_rows.as_(crew_inner),
            eq(crew_inner.user_id, dn_ticket.staff_id),
        )
        .order_by(dn_ticket.id)
        .all()
        .await
        .unwrap();
    assert_eq!(
        inner_fold,
        [
            (1, Some((1, "Ann".to_owned(), None))),
            (2, Some((2, "Bob".to_owned(), Some("b".to_owned())))),
            (3, None),
        ]
    );
}

/// Drizzle's `pgEnum('scope', ['global', 'user'])`.
#[derive(Debug, Clone, Copy, PartialEq, IntoValue, FromValue)]
enum Scope {
    Global,
    User,
}

#[derive(Debug, PartialEq, Table)]
#[table(view, name = "feature_flag_view")]
struct FeatureFlagView {
    id: i32,
    name: String,
    description: Option<String>,
    scope: Option<Scope>,
    #[column(name = "entityId")]
    entity_id: Option<String>,
    enabled: Option<bool>,
}

// integration-tests/tests/pg/common-pt1.ts:2694
// Drizzle spreads `getViewSelectedFields(featureFlagView)` into the list. Here
// the view itself stands for all its columns.
#[tokio::test]
async fn issue_4917() {
    let db = connect(
        r#"create type pg_temp.scope as enum ('global', 'user');
        create temporary table feature_flag (
            id integer primary key generated by default as identity,
            name varchar(256) not null unique,
            description text
        );
        create temporary table feature_flag_setting (
            id integer primary key generated by default as identity,
            "featureFlagId" integer not null references feature_flag(id),
            scope pg_temp.scope not null,
            "entityId" text,
            enabled boolean not null
        );
        create temporary view feature_flag_view as
            select feature_flag.id, name, description, scope, "entityId", enabled
            from feature_flag
            left join feature_flag_setting on feature_flag.id = "featureFlagId";
        insert into feature_flag (id, name) values (1, 'name');
        insert into feature_flag_setting (id, "featureFlagId", scope, enabled)
            values (1, 1, 'user', true);"#,
    )
    .await;

    let res = db
        .select((feature_flag_view,))
        .from(feature_flag_view)
        .all()
        .await
        .unwrap();

    assert_eq!(
        res,
        [(FeatureFlagView {
            id: 1,
            name: "name".to_owned(),
            description: None,
            scope: Some(Scope::User),
            entity_id: None,
            enabled: Some(true),
        },)]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(view, name = "person_with_code")]
struct PersonWithCode {
    id: uuid::Uuid,
    email: String,
    first_name: String,
    last_name: String,
    code: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "rqb_numeric_categories", ident = rqb_categories)]
struct Category {
    #[column(primary_key, default = sql!("gen_random_uuid()"))]
    id: uuid::Uuid,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "rqb_numeric_products", ident = rqb_products)]
struct Product {
    #[column(primary_key, default = sql!("gen_random_uuid()"))]
    id: uuid::Uuid,
    category_id: Option<uuid::Uuid>,
    price_uah_retail: Option<Numeric>,
    price_uah_wholesale_big: Option<Numeric>,
}

// integration-tests/tests/pg/common-pt1.ts:2831
#[tokio::test]
async fn rqb_v2_numeric_precision_preserved_in_nested_relation() {
    let db = connect(
        "create temporary table rqb_numeric_categories (
            id uuid primary key default gen_random_uuid()
        );
        create temporary table rqb_numeric_products (
            id uuid primary key default gen_random_uuid(),
            category_id uuid,
            price_uah_retail numeric,
            price_uah_wholesale_big numeric
        );",
    )
    .await;
    let category_id = uuid::Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_1111);
    let product_id = uuid::Uuid::from_u128(0x2222_2222_2222_2222_2222_2222_2222_2222);
    let retail: Numeric = "302312.1010".parse().unwrap();
    let wholesale: Numeric = "1010101010101010101.202020020202020202022020"
        .parse()
        .unwrap();
    let category = Category { id: category_id };
    db.insert(rqb_categories).values(&category).await.unwrap();
    db.insert(rqb_products)
        .values(&Product {
            id: product_id,
            category_id: Some(category_id),
            price_uah_retail: Some(retail.clone()),
            price_uah_wholesale_big: Some(wholesale.clone()),
        })
        .await
        .unwrap();

    let prices = (
        rqb_products.id,
        rqb_products.price_uah_retail,
        rqb_products.price_uah_wholesale_big,
    );
    let result = db
        .select(())
        .from(rqb_categories)
        .where_(eq(rqb_categories.id, category_id))
        .with_many(
            select(prices).from(rqb_products),
            eq(rqb_products.category_id, rqb_categories.id),
        )
        .limit(1)
        .optional()
        .await
        .unwrap();

    let product = (product_id, Some(retail), Some(wholesale));
    assert_eq!(result, Some((category, vec![product])));
}

// integration-tests/tests/pg/common-pt1.ts:2900
#[tokio::test]
async fn issue_no3856() {
    let db = connect(
        "create temporary table person (
            id uuid primary key default gen_random_uuid(),
            email text not null,
            first_name text not null,
            last_name text not null
        );
        create temporary table code (
            id uuid primary key default gen_random_uuid(),
            person_id uuid not null references person(id),
            code text not null
        );
        create temporary view person_with_code as
            select person.*, code.code from person inner join code on code.person_id = person.id;
        insert into person values
            ('11111111-1111-1111-1111-111111111111', 'test@gmail.com', 'first_name', 'last_name');
        insert into code values (
            '21111111-1111-1111-1111-111111111111',
            '11111111-1111-1111-1111-111111111111',
            'code value'
        );",
    )
    .await;

    let query = db
        .select(())
        .from(person_with_code)
        .where_(eq(person_with_code.code, "code value"));
    assert_eq!(
        query.to_sql(),
        (
            r#"select "id", "email", "first_name", "last_name", "code" from "person_with_code" where "person_with_code"."code" = $1"#
                .to_owned(),
            vec![Value::Text("code value".to_owned())]
        )
    );

    assert_eq!(
        query.all().await.unwrap(),
        [PersonWithCode {
            id: uuid::Uuid::from_u128(0x11111111_1111_1111_1111_111111111111),
            email: "test@gmail.com".to_owned(),
            first_name: "first_name".to_owned(),
            last_name: "last_name".to_owned(),
            code: "code value".to_owned(),
        }]
    );
}

fn random_string() -> String {
    "random_string".to_owned()
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "orders_1", ident = orders_1)]
struct Order1 {
    #[column(primary_key)]
    id: i32,
    region: String,
    #[column(default_fn = random_string)]
    product: String,
    amount: i32,
    quantity: i32,
}

// integration-tests/tests/pg/common-pt1.ts:236
#[tokio::test]
async fn default_function() {
    let db = connect(
        "create temporary table orders_1 (
            id serial primary key,
            region text not null,
            product text not null,
            amount integer not null,
            quantity integer not null
        );",
    )
    .await;

    let order = PartialRow::new(orders_1)
        .set(orders_1.id, 1)
        .set(orders_1.region, "Ukraine")
        .set(orders_1.amount, 1)
        .set(orders_1.quantity, 1);
    let inserted_order = db
        .insert(orders_1)
        .values(&order)
        .returning()
        .await
        .unwrap();
    let selected_order = db.select(()).from(orders_1).all().await.unwrap();

    let expected = [Order1 {
        id: 1,
        region: "Ukraine".to_owned(),
        product: "random_string".to_owned(),
        amount: 1,
        quantity: 1,
    }];
    assert_eq!(inserted_order, expected);
    assert_eq!(selected_order, expected);
}
