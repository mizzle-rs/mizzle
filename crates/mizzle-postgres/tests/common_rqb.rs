//! Cases ported from Drizzle's `integration-tests/tests/pg/common-rqb.ts`, its
//! relational queries, with `select` and `with_many`.

mod common;

use common::connect;
use jiff::civil::{DateTime, datetime};
use jiff::{Timestamp, ToSpan};
use mizzle::prelude::*;
use mizzle::{Numeric, Value};
use mizzle_postgres::Database;
use serde_json::json;
use uuid::Uuid;

/// Drizzle's `new Date(120000)`.
const TWO_MINUTES_AFTER_1970: DateTime = datetime(1970, 1, 1, 0, 2, 0, 0);

/// The users of most cases. Drizzle has a table for each case, here each
/// connection has its own temporary one.
#[derive(Debug, PartialEq, Table)]
#[table(name = "rqb_users")]
struct RqbUser {
    #[column(primary_key)]
    id: i32,
    name: String,
    created_at: DateTime,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "rqb_posts")]
struct RqbPost {
    #[column(primary_key)]
    id: i32,
    user_id: i32,
    content: Option<String>,
    created_at: DateTime,
}

const CREATE_USERS_AND_POSTS: &str = "
    create temporary table rqb_users (
        id serial primary key,
        name text not null,
        created_at timestamp(3) not null
    );
    create temporary table rqb_posts (
        id serial primary key,
        user_id integer not null,
        content text,
        created_at timestamp(3) not null
    );
";

fn rqb_user(id: i32, name: &str) -> RqbUser {
    RqbUser {
        id,
        name: name.to_owned(),
        created_at: TWO_MINUTES_AFTER_1970,
    }
}

fn rqb_post(id: i32, user_id: i32, content: Option<&str>) -> RqbPost {
    RqbPost {
        id,
        user_id,
        content: content.map(str::to_owned),
        created_at: TWO_MINUTES_AFTER_1970,
    }
}

#[expect(clippy::unwrap_used, reason = "test setup fails the test loudly")]
async fn connect_with_two_users_and_posts_of_the_first() -> Database {
    let db = connect(CREATE_USERS_AND_POSTS).await;
    db.insert(rqb_users)
        .values(&[rqb_user(1, "First"), rqb_user(2, "Second")])
        .await
        .unwrap();
    db.insert(rqb_posts)
        .values(&[
            rqb_post(1, 1, None),
            rqb_post(2, 1, Some("Has message this time")),
        ])
        .await
        .unwrap();
    db
}

/// Drizzle's `findFirst({ with: { posts: { orderBy } }, orderBy })`.
async fn first_user_with_posts<D: Session>(
    db: &D,
) -> Result<Option<(RqbUser, Vec<RqbPost>)>, D::Error> {
    db.select(())
        .from(rqb_users)
        .with_many(
            select(()).from(rqb_posts).order_by(rqb_posts.id),
            eq(rqb_posts.user_id, rqb_users.id),
        )
        .order_by(rqb_users.id)
        .limit(1)
        .optional()
        .await
}

fn first_user_and_both_posts() -> (RqbUser, Vec<RqbPost>) {
    (
        rqb_user(1, "First"),
        vec![
            rqb_post(1, 1, None),
            rqb_post(2, 1, Some("Has message this time")),
        ],
    )
}

// integration-tests/tests/pg/common-rqb.ts:84
#[tokio::test]
async fn rqb_v2_simple_find_first_with_relation() {
    let db = connect_with_two_users_and_posts_of_the_first().await;

    let result = first_user_with_posts(&db).await.unwrap();

    assert_eq!(result, Some(first_user_and_both_posts()));
}

// integration-tests/tests/pg/common-rqb.ts:579
#[tokio::test]
async fn rqb_v2_transaction_find_first_with_relation() {
    let db = connect_with_two_users_and_posts_of_the_first().await;

    let result = db
        .transaction(async |tx| first_user_with_posts(tx).await)
        .await
        .unwrap();

    assert_eq!(result, Some(first_user_and_both_posts()));
}

/// Drizzle's `findFirst()` without a filter or an order.
async fn first_user<D: Session>(db: &D) -> Result<Option<RqbUser>, D::Error> {
    db.select(()).from(rqb_users).limit(1).optional().await
}

/// Drizzle's `findFirst({ orderBy: { id: 'desc' } })`.
async fn last_user<D: Session>(db: &D) -> Result<Option<RqbUser>, D::Error> {
    db.select(())
        .from(rqb_users)
        .order_by(desc(rqb_users.id))
        .limit(1)
        .optional()
        .await
}

/// Drizzle's `findMany()`.
async fn all_users<D: Session>(db: &D) -> Result<Vec<RqbUser>, D::Error> {
    db.select(()).from(rqb_users).all().await
}

/// Drizzle's `findMany({ orderBy: { id: 'desc' } })`.
async fn users_from_last_to_first<D: Session>(db: &D) -> Result<Vec<RqbUser>, D::Error> {
    db.select(())
        .from(rqb_users)
        .order_by(desc(rqb_users.id))
        .all()
        .await
}

/// Drizzle's `findMany({ with: { author: true }, orderBy: { id: 'asc' } })`. A
/// post has at most one author, so the relation is a join.
async fn posts_with_author<D: Session>(
    db: &D,
) -> Result<Vec<(RqbPost, Option<RqbUser>)>, D::Error> {
    db.select(())
        .from(rqb_posts)
        .left_join(rqb_users, eq(rqb_users.id, rqb_posts.user_id))
        .order_by(rqb_posts.id)
        .all()
        .await
}

fn both_posts_with_their_author() -> [(RqbPost, Option<RqbUser>); 2] {
    [
        (rqb_post(1, 1, None), Some(rqb_user(1, "First"))),
        (
            rqb_post(2, 1, Some("Has message this time")),
            Some(rqb_user(1, "First")),
        ),
    ]
}

#[derive(Placeholders)]
struct UserFilter {
    filter: i32,
}

/// Drizzle's `findFirst({ where: { id: { eq: sql.placeholder('filter') } } })`.
async fn first_user_by_placeholder<D: Session>(
    db: &D,
    filter: i32,
) -> Result<Option<RqbUser>, D::Error> {
    let query = db
        .select(())
        .from(rqb_users)
        .where_(eq(rqb_users.id, UserFilter::placeholders().filter))
        .order_by(rqb_users.id)
        .limit(1)
        .prepare();
    query.optional(db, UserFilter { filter }).await
}

/// Drizzle's `findMany({ where: { id: { eq: sql.placeholder('filter') } } })`.
async fn users_by_placeholder<D: Session>(db: &D, filter: i32) -> Result<Vec<RqbUser>, D::Error> {
    let query = db
        .select(())
        .from(rqb_users)
        .where_(eq(rqb_users.id, UserFilter::placeholders().filter))
        .order_by(rqb_users.id)
        .prepare();
    query.execute(db, UserFilter { filter }).await
}

// integration-tests/tests/pg/common-rqb.ts:28
#[tokio::test]
async fn rqb_v2_simple_find_first_no_rows() {
    let db = connect(CREATE_USERS_AND_POSTS).await;

    let result = first_user(&db).await.unwrap();

    assert_eq!(result, None);
}

// integration-tests/tests/pg/common-rqb.ts:46
#[tokio::test]
async fn rqb_v2_simple_find_first_multiple_rows() {
    let db = connect_with_two_users_and_posts_of_the_first().await;

    let result = last_user(&db).await.unwrap();

    assert_eq!(result, Some(rqb_user(2, "Second")));
}

// integration-tests/tests/pg/common-rqb.ts:175
#[tokio::test]
async fn rqb_v2_simple_find_first_placeholders() {
    let db = connect_with_two_users_and_posts_of_the_first().await;

    let result = first_user_by_placeholder(&db, 2).await.unwrap();

    assert_eq!(result, Some(rqb_user(2, "Second")));
}

// integration-tests/tests/pg/common-rqb.ts:326
#[tokio::test]
async fn rqb_v2_simple_find_many_no_rows() {
    let db = connect(CREATE_USERS_AND_POSTS).await;

    let result = all_users(&db).await.unwrap();

    assert_eq!(result, []);
}

// integration-tests/tests/pg/common-rqb.ts:344
#[tokio::test]
async fn rqb_v2_simple_find_many_multiple_rows() {
    let db = connect_with_two_users_and_posts_of_the_first().await;

    let result = users_from_last_to_first(&db).await.unwrap();

    assert_eq!(result, [rqb_user(2, "Second"), rqb_user(1, "First")]);
}

// integration-tests/tests/pg/common-rqb.ts:386
#[tokio::test]
async fn rqb_v2_simple_find_many_with_relation() {
    let db = connect_with_two_users_and_posts_of_the_first().await;

    let result = posts_with_author(&db).await.unwrap();

    assert_eq!(result, both_posts_with_their_author());
}

// integration-tests/tests/pg/common-rqb.ts:472
#[tokio::test]
async fn rqb_v2_simple_find_many_placeholders() {
    let db = connect_with_two_users_and_posts_of_the_first().await;

    let result = users_by_placeholder(&db, 2).await.unwrap();

    assert_eq!(result, [rqb_user(2, "Second")]);
}

// integration-tests/tests/pg/common-rqb.ts:519
#[tokio::test]
async fn rqb_v2_transaction_find_first_no_rows() {
    let db = connect(CREATE_USERS_AND_POSTS).await;

    let result = db
        .transaction(async |tx| first_user(tx).await)
        .await
        .unwrap();

    assert_eq!(result, None);
}

// integration-tests/tests/pg/common-rqb.ts:539
#[tokio::test]
async fn rqb_v2_transaction_find_first_multiple_rows() {
    let db = connect_with_two_users_and_posts_of_the_first().await;

    let result = db
        .transaction(async |tx| last_user(tx).await)
        .await
        .unwrap();

    assert_eq!(result, Some(rqb_user(2, "Second")));
}

// integration-tests/tests/pg/common-rqb.ts:666
#[tokio::test]
async fn rqb_v2_transaction_find_first_placeholders() {
    let db = connect_with_two_users_and_posts_of_the_first().await;

    let result = db
        .transaction(async |tx| first_user_by_placeholder(tx, 2).await)
        .await
        .unwrap();

    assert_eq!(result, Some(rqb_user(2, "Second")));
}

// integration-tests/tests/pg/common-rqb.ts:715
#[tokio::test]
async fn rqb_v2_transaction_find_many_no_rows() {
    let db = connect(CREATE_USERS_AND_POSTS).await;

    let result = db
        .transaction(async |tx| all_users(tx).await)
        .await
        .unwrap();

    assert_eq!(result, []);
}

// integration-tests/tests/pg/common-rqb.ts:735
#[tokio::test]
async fn rqb_v2_transaction_find_many_multiple_rows() {
    let db = connect_with_two_users_and_posts_of_the_first().await;

    let result = db
        .transaction(async |tx| users_from_last_to_first(tx).await)
        .await
        .unwrap();

    assert_eq!(result, [rqb_user(2, "Second"), rqb_user(1, "First")]);
}

// integration-tests/tests/pg/common-rqb.ts:779
#[tokio::test]
async fn rqb_v2_transaction_find_many_with_relation() {
    let db = connect_with_two_users_and_posts_of_the_first().await;

    let result = db
        .transaction(async |tx| posts_with_author(tx).await)
        .await
        .unwrap();

    assert_eq!(result, both_posts_with_their_author());
}

// integration-tests/tests/pg/common-rqb.ts:867
#[tokio::test]
async fn rqb_v2_transaction_find_many_placeholders() {
    let db = connect_with_two_users_and_posts_of_the_first().await;

    let result = db
        .transaction(async |tx| users_by_placeholder(tx, 2).await)
        .await
        .unwrap();

    assert_eq!(result, [rqb_user(2, "Second")]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "tasks")]
struct Task {
    #[column(primary_key)]
    id: i32,
    parent_id: Option<i32>,
    title: String,
}

struct Subtask;

impl Alias for Subtask {
    const NAME: &'static str = "subtask";
}

// integration-tests/tests/pg/common-rqb.ts:1235
#[tokio::test]
async fn issue_4509() {
    let db = connect(
        "create temporary table tasks (
            id integer primary key,
            parent_id integer references tasks (id) on delete cascade,
            title text not null
        );",
    )
    .await;
    let task = |id, parent_id, title: &str| Task {
        id,
        parent_id,
        title: title.to_owned(),
    };
    db.insert(tasks)
        .values(&[
            task(1, None, "1"),
            task(2, Some(1), "2"),
            task(3, None, "3"),
        ])
        .await
        .unwrap();

    let subtasks = tasks.alias::<Subtask>();
    let result = db
        .select(())
        .from(tasks)
        .where_(is_null(tasks.parent_id))
        .with_many(subtasks, eq(subtasks.parent_id, tasks.id))
        .order_by(tasks.id)
        .all()
        .await
        .unwrap();

    assert_eq!(
        result,
        [
            (task(1, None, "1"), vec![task(2, Some(1), "2")]),
            (task(3, None, "3"), vec![]),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "users")]
struct User {
    #[column(primary_key)]
    id: i64,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "posts")]
struct Post {
    #[column(primary_key)]
    id: i64,
    title: String,
    author: i64,
}

// integration-tests/tests/pg/common-rqb.ts:1293
#[tokio::test]
async fn issue_5760_bigint_precision() {
    let db = connect(
        "create temporary table users (id bigint primary key);
         create temporary table posts (
            id bigint primary key,
            title text not null,
            author bigint not null references users (id) on delete cascade
         );",
    )
    .await;
    let post = |id, title: &str| Post {
        id,
        title: title.to_owned(),
        author: 1_000_000_000_000_000_001,
    };
    let user = User {
        id: 1_000_000_000_000_000_001,
    };
    db.insert(users).values(&user).await.unwrap();
    db.insert(posts)
        .values(&[
            post(1_000_000_000_000_000_002, "foo"),
            post(1_000_000_000_000_000_003, "bar"),
        ])
        .await
        .unwrap();

    let result = db
        .select(())
        .from(users)
        .with_many(
            select(()).from(posts).order_by(posts.id),
            eq(posts.author, users.id),
        )
        .all()
        .await
        .unwrap();

    assert_eq!(
        result,
        [(
            user,
            vec![
                post(1_000_000_000_000_000_002, "foo"),
                post(1_000_000_000_000_000_003, "bar"),
            ]
        )]
    );
}

// integration-tests/tests/pg/common-rqb.ts:223 and :275, which are the same.
// Drizzle checks only the type of the result. Every session has a user
// (`optional: false`), so the relation is an inner join.
#[tokio::test]
async fn rqb_v2_simple_find_first_result_type() {
    #[derive(Debug, PartialEq, Table)]
    #[table(name = "users")]
    struct User {
        #[column(primary_key)]
        id: String,
        email: String,
        password: String,
    }

    #[derive(Debug, PartialEq, Table)]
    #[table(name = "user_sessions")]
    struct UserSession {
        #[column(primary_key)]
        id: String,
        user_id: String,
        expires_at: Timestamp,
    }

    let db = connect(
        "create temporary table users (
            id text primary key,
            email text not null unique,
            password text not null
        );
        create temporary table user_sessions (
            id text primary key,
            user_id text not null references users (id),
            expires_at timestamptz not null
        );",
    )
    .await;

    let result: Option<(UserSession, User)> = db
        .select(())
        .from(user_sessions)
        .inner_join(users, eq(users.id, user_sessions.user_id))
        .where_(eq(user_sessions.id, ""))
        .limit(1)
        .optional()
        .await
        .unwrap();

    assert_eq!(result, None);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "rqb_users_17", ident = rqb_users_17)]
struct UserWithCustomColumn {
    #[column(primary_key, sql_type = "serial")]
    id: i32,
    name: String,
    email: String,
    #[column(default = sql!("now()"))]
    created_at: DateTime,
    test: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "rqb_orders_17", ident = rqb_orders_17)]
struct OrderOfUser {
    #[column(primary_key, sql_type = "serial")]
    id: i32,
    user_id: i32,
    amount: i32,
    status: String,
    #[column(default = sql!("now()"))]
    created_at: DateTime,
}

// integration-tests/tests/pg/common-rqb.ts:917. Drizzle builds the columns of
// `users` in a function, and the type of `test` was lost there. A struct names
// all its columns.
#[tokio::test]
async fn rqb_v2_find_many_table_creation_func() {
    let db = connect(
        "create temporary table rqb_users_17 (
            id serial primary key,
            name text not null,
            email text not null unique,
            created_at timestamp not null default now(),
            test text not null
        );
        create temporary table rqb_orders_17 (
            id serial primary key,
            user_id integer not null references rqb_users_17 (id),
            amount integer not null,
            status text not null,
            created_at timestamp not null default now()
        );",
    )
    .await;
    db.insert(rqb_users_17)
        .columns((
            rqb_users_17.id,
            rqb_users_17.email,
            rqb_users_17.name,
            rqb_users_17.test,
        ))
        .values([(1, "a", "b", "c"), (2, "aa", "bb", "cc")])
        .await
        .unwrap();
    db.insert(rqb_orders_17)
        .columns((
            rqb_orders_17.user_id,
            rqb_orders_17.amount,
            rqb_orders_17.status,
        ))
        .values([(1, 11, "delivered"), (2, 22, "delivered")])
        .await
        .unwrap();

    let orders_with_user = db
        .select((rqb_orders_17, (rqb_users_17.id, rqb_users_17.test)))
        .from(rqb_orders_17)
        .left_join(rqb_users_17, eq(rqb_users_17.id, rqb_orders_17.user_id))
        .order_by(rqb_orders_17.id)
        .all()
        .await
        .unwrap();

    let amounts_and_users: Vec<_> = orders_with_user
        .into_iter()
        .map(|(order, user)| (order.amount, user))
        .collect();
    assert_eq!(
        amounts_and_users,
        [
            (11, Some((1, "c".to_owned()))),
            (22, Some((2, "cc".to_owned()))),
        ]
    );
}

#[derive(Debug, Clone, Copy, PartialEq, IntoValue, FromValue)]
#[pg_enum(name = "status")]
enum WorkStatus {
    #[mizzle(label = "IN_PROGRESS")]
    InProgress,
    #[mizzle(label = "CANCELED")]
    Canceled,
    #[mizzle(label = "CLOSED")]
    Closed,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "rqb_users_18", ident = rqb_users_18)]
struct User18 {
    #[column(primary_key)]
    id: i32,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "rqb_orders_18", ident = rqb_orders_18)]
struct Order18 {
    #[column(primary_key, sql_type = "serial")]
    id: i32,
    user_id: i32,
    status: Option<WorkStatus>,
}

// integration-tests/tests/pg/common-rqb.ts:987. Drizzle's SQL calls the table `d0`
// and has a second pair of parentheses around each count.
#[tokio::test]
async fn rqb_v2_find_many_count() {
    let db = connect(
        "create type pg_temp.status as enum ('IN_PROGRESS', 'CANCELED', 'CLOSED');
        create temporary table rqb_users_18 (id serial primary key);
        create temporary table rqb_orders_18 (
            id serial primary key,
            user_id integer not null references rqb_users_18 (id),
            status pg_temp.status
        );",
    )
    .await;
    db.insert(rqb_users_18)
        .values(&[User18 { id: 1 }, User18 { id: 2 }])
        .await
        .unwrap();
    db.insert(rqb_orders_18)
        .columns((rqb_orders_18.user_id, rqb_orders_18.status))
        .values([
            (1, Some(WorkStatus::Canceled)),
            (2, Some(WorkStatus::InProgress)),
        ])
        .await
        .unwrap();

    let active_orders = db
        .count(rqb_orders_18)
        .correlated_with(rqb_users_18)
        .where_(and([
            eq(rqb_orders_18.user_id, rqb_users_18.id),
            not(in_array(
                rqb_orders_18.status,
                [Some(WorkStatus::Canceled), Some(WorkStatus::Closed)],
            )),
        ]));
    let query = db
        .select((
            rqb_users_18.id,
            active_orders.as_value().as_("activeOrders"),
            db.count(rqb_orders_18).as_value().as_("allOrders"),
        ))
        .from(rqb_users_18);

    let (sql, params) = query.to_sql();
    assert_eq!(
        sql,
        r#"select "id", (select count(*) from "rqb_orders_18" where (("rqb_orders_18"."user_id" = "rqb_users_18"."id") and (not ("rqb_orders_18"."status" in ($1, $2))))) as "activeOrders", (select count(*) from "rqb_orders_18") as "allOrders" from "rqb_users_18""#
    );
    assert_eq!(
        params,
        [
            Value::Text("CANCELED".to_owned()),
            Value::Text("CLOSED".to_owned()),
        ]
    );
    let result = query.order_by(rqb_users_18.id).all().await.unwrap();
    assert_eq!(result, [(1, 0, 2), (2, 1, 2)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "rqb_order_19", ident = rqb_order_19)]
struct Order19 {
    #[column(primary_key)]
    id: i32,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "rqb_order_item_19", ident = rqb_order_item_19)]
struct OrderItem19 {
    #[column(primary_key)]
    id: i32,
    #[column(name = "orderId")]
    order_id: Option<i32>,
}

// integration-tests/tests/pg/common-rqb.ts:1050. Drizzle writes the whole subquery
// as `sql`.
#[tokio::test]
async fn rqb_v2_find_many_extras() {
    let db = connect(
        r#"create temporary table rqb_order_19 (id integer primary key);
        create temporary table rqb_order_item_19 (
            id integer primary key,
            "orderId" integer references rqb_order_19 (id)
        );"#,
    )
    .await;
    db.insert(rqb_order_19)
        .values(&[Order19 { id: 1 }, Order19 { id: 2 }])
        .await
        .unwrap();
    let item_of_the_first = |id| OrderItem19 {
        id,
        order_id: Some(1),
    };
    db.insert(rqb_order_item_19)
        .values(&[item_of_the_first(1), item_of_the_first(2)])
        .await
        .unwrap();

    let item_count = select((sql!(i64, "count(*)"),))
        .from(rqb_order_item_19)
        .correlated_with(rqb_order_19)
        .where_(sql!("{} = {}", rqb_order_item_19.order_id, rqb_order_19.id));
    let query = db
        .select((rqb_order_19.id, item_count.as_value().as_("itemCount")))
        .from(rqb_order_19);

    assert_eq!(
        query.to_sql(),
        (
            r#"select "id", (select count(*) from "rqb_order_item_19" where "rqb_order_item_19"."orderId" = "rqb_order_19"."id") as "itemCount" from "rqb_order_19""#
                .to_owned(),
            vec![]
        )
    );
    let result = query.order_by(rqb_order_19.id).all().await.unwrap();
    assert_eq!(result, [(1, Some(2)), (2, Some(0))]);
}

#[rustfmt::skip]
#[derive(Debug, PartialEq, Table)]
#[table(name = "prices")]
struct Price {
    #[column(primary_key)]
    id: i32,
    col0: Option<Numeric>, col1: Option<Numeric>, col2: Option<Numeric>,
    col3: Option<Numeric>, col4: Option<Numeric>, col5: Option<Numeric>,
    col6: Option<Numeric>, col7: Option<Numeric>, col8: Option<Numeric>,
    col9: Option<Numeric>, col10: Option<Numeric>, col11: Option<Numeric>,
    col12: Option<Numeric>, col13: Option<Numeric>, col14: Option<Numeric>,
    col15: Option<Numeric>, col16: Option<Numeric>, col17: Option<Numeric>,
    col18: Option<Numeric>, col19: Option<Numeric>, col20: Option<Numeric>,
    col21: Option<Numeric>, col22: Option<Numeric>, col23: Option<Numeric>,
    col24: Option<Numeric>, col25: Option<Numeric>, col26: Option<Numeric>,
    col27: Option<Numeric>, col28: Option<Numeric>, col29: Option<Numeric>,
    col30: Option<Numeric>, col31: Option<Numeric>, col32: Option<Numeric>,
    col33: Option<Numeric>, col34: Option<Numeric>, col35: Option<Numeric>,
    col36: Option<Numeric>, col37: Option<Numeric>, col38: Option<Numeric>,
    col39: Option<Numeric>, col40: Option<Numeric>, col41: Option<Numeric>,
    col42: Option<Numeric>, col43: Option<Numeric>, col44: Option<Numeric>,
    col45: Option<Numeric>, col46: Option<Numeric>, col47: Option<Numeric>,
    col48: Option<Numeric>, col49: Option<Numeric>, col50: Option<Numeric>,
    col51: Option<Numeric>, col52: Option<Numeric>, col53: Option<Numeric>,
    col54: Option<Numeric>, col55: Option<Numeric>, col56: Option<Numeric>,
    col57: Option<Numeric>, col58: Option<Numeric>, col59: Option<Numeric>,
    col60: Option<Numeric>, col61: Option<Numeric>, col62: Option<Numeric>,
    col63: Option<Numeric>, col64: Option<Numeric>, col65: Option<Numeric>,
    col66: Option<Numeric>, col67: Option<Numeric>, col68: Option<Numeric>,
    col69: Option<Numeric>, col70: Option<Numeric>, col71: Option<Numeric>,
    col72: Option<Numeric>, col73: Option<Numeric>, col74: Option<Numeric>,
    col75: Option<Numeric>, col76: Option<Numeric>, col77: Option<Numeric>,
    col78: Option<Numeric>, col79: Option<Numeric>, col80: Option<Numeric>,
    col81: Option<Numeric>, col82: Option<Numeric>, col83: Option<Numeric>,
    col84: Option<Numeric>, col85: Option<Numeric>, col86: Option<Numeric>,
    col87: Option<Numeric>, col88: Option<Numeric>, col89: Option<Numeric>,
    col90: Option<Numeric>, col91: Option<Numeric>, col92: Option<Numeric>,
    col93: Option<Numeric>, col94: Option<Numeric>, col95: Option<Numeric>,
    col96: Option<Numeric>, col97: Option<Numeric>, col98: Option<Numeric>,
    col99: Option<Numeric>, col100: Option<Numeric>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "entity")]
struct Entity {
    #[column(primary_key)]
    id: i32,
    price_id: Option<i32>,
}

// integration-tests/tests/pg/common-rqb.ts:1088. A Postgres function takes at most 100
// arguments, so JSON built from the columns of a wide row can fail. The `row(..)` of
// `with_many` is not a function, so the test reads the price that way too.
#[tokio::test]
async fn rqb_v2_find_first_100_columns_in_table() {
    let price_columns: String = (0..101)
        .map(|i| format!(", col{i} numeric(20, 2)"))
        .collect();
    let db = connect(&format!(
        "create temporary table prices (id integer primary key{price_columns});
        create temporary table entity (
            id serial primary key,
            price_id integer references prices (id)
        );
        insert into prices (id, col0, col1, col100) values (1, 23, 24, 25);"
    ))
    .await;
    let entity_with_price = || Entity {
        id: 1,
        price_id: Some(1),
    };
    db.insert(entity)
        .values(&entity_with_price())
        .await
        .unwrap();

    let joined = db
        .select(())
        .from(entity)
        .left_join(prices, eq(prices.id, entity.price_id))
        .limit(1)
        .optional()
        .await
        .unwrap();
    let nested = db
        .select(())
        .from(entity)
        .with_many(prices, eq(prices.id, entity.price_id))
        .limit(1)
        .optional()
        .await
        .unwrap();

    let (joined_entity, joined_price) = joined.unwrap();
    let joined_price = joined_price.unwrap();
    let numeric = |text: &str| Some(text.parse::<Numeric>().unwrap());
    assert_eq!(joined_entity, entity_with_price());
    assert_eq!(joined_price.col0, numeric("23.00"));
    assert_eq!(joined_price.col1, numeric("24.00"));
    assert_eq!(joined_price.col2, None);
    assert_eq!(joined_price.col100, numeric("25.00"));
    assert_eq!(nested, Some((entity_with_price(), vec![joined_price])));
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "candidates")]
struct Candidate {
    #[column(primary_key)]
    id: Uuid,
    created_on: DateTime,
    email: String,
    first_name: String,
    last_name: String,
    phone: String,
    profile_link: Option<String>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "job_candidacy")]
struct JobCandidacy {
    #[column(primary_key)]
    id: Uuid,
    created_on: DateTime,
    candidate_id: Uuid,
    status: WorkStatus,
}

// integration-tests/tests/pg/common-rqb.ts:1352. Drizzle compares only the SQL, which
// names the outer table wrongly there (`"candidates"."id"`, but `from "candidates"
// as "d0"`).
#[test]
fn issue_4169() {
    let active_jobs = select((count(),))
        .from(job_candidacy)
        .correlated_with(candidates)
        .where_(and([
            eq(job_candidacy.candidate_id, candidates.id),
            not(in_array(
                job_candidacy.status,
                [WorkStatus::Canceled, WorkStatus::Closed],
            )),
        ]))
        .as_value();

    let (sql, params) = select((
        candidates.id,
        candidates.email,
        candidates.first_name,
        candidates.last_name,
        candidates.phone,
        candidates.profile_link,
        active_jobs.as_("activeJobs"),
    ))
    .from(candidates)
    .to_sql();

    assert_eq!(
        sql,
        r#"select "id", "email", "first_name", "last_name", "phone", "profile_link", (select count(*) from "job_candidacy" where (("job_candidacy"."candidate_id" = "candidates"."id") and (not ("job_candidacy"."status" in ($1, $2))))) as "activeJobs" from "candidates""#
    );
    assert_eq!(
        params,
        [
            Value::Text("CANCELED".to_owned()),
            Value::Text("CLOSED".to_owned()),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "parent")]
struct Parent {
    #[column(primary_key, sql_type = "serial")]
    id: i32,
    #[column(name = "parentVal")]
    parent_val: Option<Numeric>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "child")]
struct Child {
    #[column(name = "parentId", sql_type = "serial")]
    parent_id: i32,
    #[column(name = "childVal")]
    child_val: Option<Numeric>,
}

// integration-tests/tests/pg/common-rqb.ts:1429
#[tokio::test]
async fn issue_3943() {
    let db = connect(
        r#"create temporary table parent (id serial primary key, "parentVal" numeric);
        create temporary table child (
            "parentId" serial references parent (id),
            "childVal" numeric
        );"#,
    )
    .await;
    let parent_val: Numeric = "12.34".parse().unwrap();
    let child_val: Numeric = "56.78".parse().unwrap();

    let parent_res = db
        .insert(parent)
        .values(&PartialRow::new(parent).set(parent.parent_val, Some(parent_val.clone())))
        .returning()
        .one()
        .await
        .unwrap();
    let new_child = Child {
        parent_id: parent_res.id,
        child_val: Some(child_val),
    };
    db.insert(child).values(&new_child).await.unwrap();
    let res = db
        .select(())
        .from(child)
        .left_join(parent, eq(parent.id, child.parent_id))
        .limit(1)
        .optional()
        .await
        .unwrap();

    let expected_parent = Parent {
        id: 1,
        parent_val: Some(parent_val),
    };
    assert_eq!(res, Some((new_child, Some(expected_parent))));
}

// integration-tests/tests/pg/common-rqb.ts:1468. In Drizzle a timestamp read as a
// string had another format in a nested row. Here it must be the same value.
#[tokio::test]
async fn issue_3400() {
    #[derive(Debug, PartialEq, Table)]
    #[table(name = "users")]
    struct User {
        #[column(primary_key, sql_type = "varchar(191)")]
        id: String,
        #[column(sql_type = "timestamp(3)", default = sql!("current_timestamp(3)"))]
        created_at: DateTime,
    }

    #[derive(Debug, PartialEq, Table)]
    #[table(name = "posts")]
    struct Post {
        #[column(primary_key, sql_type = "varchar(191)")]
        id: String,
        #[column(sql_type = "timestamp(3)", default = sql!("current_timestamp(3)"))]
        created_at: DateTime,
        #[column(sql_type = "varchar(191)")]
        author_id: String,
    }

    let db = connect(
        "create temporary table users (
            id varchar(191) primary key,
            created_at timestamp(3) not null default current_timestamp(3)
        );
        create temporary table posts (
            id varchar(191) primary key,
            created_at timestamp(3) not null default current_timestamp(3),
            author_id varchar(191) not null
        );",
    )
    .await;
    db.insert(users)
        .columns((users.id,))
        .values([("user_123",)])
        .await
        .unwrap();
    db.insert(posts)
        .columns((posts.id, posts.author_id))
        .values([("post_123", "user_123")])
        .await
        .unwrap();

    let user = db.select(()).from(users).limit(1).one().await.unwrap();
    let post = db.select(()).from(posts).limit(1).one().await.unwrap();
    let nested = db
        .select(())
        .from(posts)
        .left_join(users, eq(users.id, posts.author_id))
        .limit(1)
        .one()
        .await
        .unwrap();

    assert_eq!(nested, (post, Some(user)));
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "corrupt_jsonb_demo")]
struct CorruptJsonbDemo {
    #[column(primary_key, sql_type = "serial")]
    id: i32,
    data: serde_json::Value,
}

// integration-tests/tests/pg/common-rqb.ts:1527
#[tokio::test]
async fn issue_2279() {
    let db = connect(
        r#"create temporary table corrupt_jsonb_demo (
            id serial primary key,
            data jsonb not null
        );
        insert into corrupt_jsonb_demo (data) values ('{"a": 1}');"#,
    )
    .await;

    let res = db.select(()).from(corrupt_jsonb_demo).one().await.unwrap();
    db.update(corrupt_jsonb_demo)
        .set(corrupt_jsonb_demo.data, res.data)
        .where_(eq(corrupt_jsonb_demo.id, res.id))
        .await
        .unwrap();
    let res2 = db.select(()).from(corrupt_jsonb_demo).all().await.unwrap();

    assert_eq!(
        res2,
        [CorruptJsonbDemo {
            id: 1,
            data: json!({ "a": 1 }),
        }]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "root_table_6580_callback", ident = root_table)]
struct Root {
    #[column(primary_key)]
    id: Uuid,
    related_id: Uuid,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "account_table_6580_callback", ident = account_table)]
struct Account {
    #[column(primary_key)]
    id: Uuid,
    root_id: Uuid,
    provider: String,
}

// integration-tests/tests/pg/common-rqb.ts:1553
#[tokio::test]
async fn issue_6580_correlated_exists_with_root_table_column() {
    let db = connect(
        "create temporary table root_table_6580_callback (
            id uuid primary key,
            related_id uuid not null
        );
        create temporary table account_table_6580_callback (
            id uuid primary key,
            root_id uuid not null,
            provider text not null
        );",
    )
    .await;
    let root_id = Uuid::from_u128(0x550e_8400_e29b_41d4_a716_4466_5544_0000);
    let id_without_account = Uuid::from_u128(0x550e_8400_e29b_41d4_a716_4466_5544_0001);
    let root = |id| Root {
        id,
        related_id: root_id,
    };
    db.insert(root_table)
        .values(&[root(root_id), root(id_without_account)])
        .await
        .unwrap();
    db.insert(account_table)
        .values(&Account {
            id: Uuid::from_u128(0x550e_8400_e29b_41d4_a716_4466_5544_0002),
            root_id,
            provider: "github".to_owned(),
        })
        .await
        .unwrap();

    let first_with_an_account = async |id: Uuid| {
        let account = db
            .select((account_table.id,))
            .from(account_table)
            .correlated_with(root_table)
            .where_(and([
                eq(account_table.provider, "github"),
                eq(account_table.root_id, root_table.id),
            ]));
        db.select(())
            .from(root_table)
            .where_(and([eq(root_table.id, id), exists(account)]))
            .limit(1)
            .optional()
            .await
            .unwrap()
    };

    assert_eq!(first_with_an_account(root_id).await, Some(root(root_id)));
    // Not in Drizzle: a row that only the `exists` leaves out.
    assert_eq!(first_with_an_account(id_without_account).await, None);
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "rqb_shape_owners", ident = owners)]
struct Owner {
    #[column(primary_key)]
    id: i32,
    name: String,
    score: i32,
    tags: Vec<String>,
    meta: serde_json::Value,
    created_at: DateTime,
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "rqb_shape_items", ident = items)]
struct Item {
    #[column(primary_key)]
    id: i32,
    owner_id: i32,
    label: String,
}

fn odd_or_even(i: i32) -> &'static str {
    if i % 2 == 1 { "odd" } else { "even" }
}

fn owner(i: i32) -> Owner {
    Owner {
        id: i,
        name: format!("owner{i}"),
        score: i * 10,
        tags: vec![format!("t{i}"), odd_or_even(i).to_owned()],
        meta: json!({ "k": i, "group": i % 3, "list": [i, i + 1] }),
        created_at: datetime(2001, 9, 9, 1, 46, 40, 0) + i.seconds(),
    }
}

fn item(owner_id: i32, j: i32) -> Item {
    Item {
        id: owner_id * 10 + j,
        owner_id,
        label: format!("l{j}"),
    }
}

/// The owners with an id in 1 to 6 that `keep` accepts.
fn owners_where(keep: impl Fn(i32) -> bool) -> Vec<Owner> {
    (1..=6).filter(|&id| keep(id)).map(owner).collect()
}

#[expect(clippy::unwrap_used, reason = "test setup fails the test loudly")]
async fn connect_with_owners_and_items() -> Database {
    let db = connect(
        "create temporary table rqb_shape_owners (
            id integer primary key,
            name text not null,
            score integer not null,
            tags text[] not null,
            meta jsonb not null,
            created_at timestamp(3) not null
        );
        create temporary table rqb_shape_items (
            id integer primary key,
            owner_id integer not null,
            label text not null
        );",
    )
    .await;
    db.insert(owners)
        .values(&owners_where(|_| true))
        .await
        .unwrap();
    let all_items: Vec<Item> = (1..=6)
        .flat_map(|owner_id| (1..=3).map(move |j| item(owner_id, j)))
        .collect();
    db.insert(items).values(&all_items).await.unwrap();
    db
}

#[expect(clippy::unwrap_used, reason = "a failed query fails the test loudly")]
async fn find_owners(db: &Database, condition: Condition<OwnerTable>) -> Vec<Owner> {
    db.select(())
        .from(owners)
        .where_(condition)
        .order_by(owners.id)
        .all()
        .await
        .unwrap()
}

/// Each query runs several times on one connection, with other values each time,
/// so a statement that is prepared once must not keep a value.
// integration-tests/tests/pg/common-rqb.ts:1595
#[tokio::test]
async fn rqb_v2_one_shape_run_again_with_other_values() {
    let db = connect_with_owners_and_items().await;

    for _round in 0..3 {
        for i in 1..=6 {
            owners_by_their_columns(&db, i).await;
            owners_by_their_lists_and_json(&db, i).await;
            owners_and_items_together(&db, i).await;
        }
    }
}

async fn owners_by_their_columns(db: &Database, i: i32) {
    let name = format!("owner{i}");
    let score = i * 10;

    assert_eq!(find_owners(db, eq(owners.id, i)).await, [owner(i)]);
    assert_eq!(
        find_owners(db, eq(owners.name, name.as_str())).await,
        [owner(i)]
    );
    assert_eq!(
        find_owners(
            db,
            and([gt(owners.score, score), lte(owners.score, score + 20)])
        )
        .await,
        owners_where(|id| id > i && id <= i + 2)
    );
    assert_eq!(
        find_owners(db, like(owners.name, format!("%{i}"))).await,
        [owner(i)]
    );
    assert_eq!(
        find_owners(db, in_array(owners.id, [i, 7 - i])).await,
        owners_where(|id| id == i || id == 7 - i)
    );
    assert_eq!(
        find_owners(db, gt(owners.created_at, owner(i).created_at)).await,
        owners_where(|id| id > i)
    );
    assert_eq!(
        find_owners(
            db,
            or([
                eq(owners.id, i),
                and([gte(owners.score, 50), not(eq(owners.name, name.as_str()))]),
            ])
        )
        .await,
        owners_where(|id| id == i || id >= 5)
    );
}

async fn owners_by_their_lists_and_json(db: &Database, i: i32) {
    let own_tag = format!("t{i}");
    let parity = odd_or_even(i);

    assert_eq!(
        find_owners(db, array_contains(owners.tags, [own_tag.as_str()])).await,
        [owner(i)]
    );
    assert_eq!(
        find_owners(db, array_contains(owners.tags, [parity, own_tag.as_str()])).await,
        [owner(i)]
    );
    assert_eq!(
        find_owners(db, array_overlaps(owners.tags, [parity])).await,
        owners_where(|id| id % 2 == i % 2)
    );
    assert_eq!(
        find_owners(db, eq(owners.tags, owner(i).tags)).await,
        [owner(i)]
    );
    assert_eq!(
        find_owners(db, eq(owners.meta, owner(i).meta)).await,
        [owner(i)]
    );
}

#[expect(clippy::unwrap_used, reason = "a failed query fails the test loudly")]
async fn owners_and_items_together(db: &Database, i: i32) {
    let page = db
        .select(())
        .from(owners)
        .order_by(owners.id)
        .limit(i64::from(i))
        .offset(i64::from(6 - i))
        .all()
        .await
        .unwrap();
    assert_eq!(page, owners_where(|id| id > 6 - i));

    let left_out = i % 3 + 1;
    let limit = i64::from(i % 2 + 1);
    let some_items = select(())
        .from(items)
        .where_(ne(items.label, format!("l{left_out}")))
        .order_by(items.id)
        .limit(limit);
    let with_items = db
        .select((owners.id, owners.name))
        .from(owners)
        .where_(eq(owners.id, i))
        .with_many(some_items, eq(items.owner_id, owners.id))
        .limit(1)
        .optional()
        .await
        .unwrap();
    let expected_items = (1..=3)
        .filter(|&j| j != left_out)
        .map(|j| item(i, j))
        .take(usize::try_from(limit).unwrap())
        .collect();
    assert_eq!(with_items, Some(((i, owner(i).name), expected_items)));

    let its_first_item = select(()).from(items).correlated_with(owners).where_(and([
        eq(items.owner_id, owners.id),
        eq(items.id, i * 10 + 1),
    ]));
    assert_eq!(find_owners(db, exists(its_first_item)).await, [owner(i)]);

    let item_with_owner = db
        .select((items, owners.name))
        .from(items)
        .left_join(owners, eq(owners.id, items.owner_id))
        .where_(eq(items.id, i * 10 + 2))
        .limit(1)
        .optional()
        .await
        .unwrap();
    assert_eq!(item_with_owner, Some((item(i, 2), Some(owner(i).name))));
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "rqb_sequence_rows", ident = sequence_rows)]
struct SequenceRow {
    #[column(primary_key)]
    id: i32,
    slug: String,
    bio: Option<String>,
    meta: serde_json::Value,
    tags: Vec<String>,
}

fn rows_of_the_sequences() -> Vec<SequenceRow> {
    let row = |id, bio: Option<&str>, meta, tags: &[&str]| SequenceRow {
        id,
        slug: format!("s{id}"),
        bio: bio.map(str::to_owned),
        meta,
        tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
    };
    vec![
        row(1, None, json!({ "a": { "b": [1] } }), &["a"]),
        row(2, Some("b2"), json!({ "a": { "b": [2] } }), &["b"]),
        row(3, None, json!([1, "a"]), &["a", "b"]),
        row(4, Some("b4"), json!([1, "a", 2, "b"]), &["c", "d"]),
        row(5, None, json!([1, 2]), &["a", "c"]),
        row(6, Some("b6"), json!([3, 4]), &["d", "c"]),
    ]
}

type SequenceRowIds<'a> = Select<SequenceRowTable, &'a Database, (Column<SequenceRowTable, i32>,)>;

fn all_ids(db: &Database) -> SequenceRowIds<'_> {
    db.select((sequence_rows.id,))
        .from(sequence_rows)
        .order_by(sequence_rows.id)
}

#[expect(clippy::unwrap_used, reason = "a failed query fails the test loudly")]
async fn ids(query: SequenceRowIds<'_>) -> Vec<i32> {
    let rows = query.all().await.unwrap();
    rows.into_iter().map(|(id,)| id).collect()
}

fn ids_where(keep: impl Fn(&SequenceRow) -> bool) -> Vec<i32> {
    let rows = rows_of_the_sequences();
    rows.iter()
        .filter(|row| keep(row))
        .map(|row| row.id)
        .collect()
}

/// The values starting from each of them in turn, twice around.
fn every_order<T: Clone>(values: &[T]) -> Vec<T> {
    (0..values.len())
        .flat_map(|first| values.iter().cycle().skip(first).take(values.len() * 2))
        .cloned()
        .collect()
}

/// Values that decide the SQL, not only its parameters. Each one runs after each
/// other one on one connection, so a cached statement must not answer for another
/// value.
// integration-tests/tests/pg/common-rqb.ts:1695
#[tokio::test]
async fn rqb_v2_values_that_change_the_query_in_sequences() {
    let db = connect(
        "create temporary table rqb_sequence_rows (
            id integer primary key,
            slug text not null,
            bio text,
            meta jsonb not null,
            tags text[] not null
        );",
    )
    .await;
    db.insert(sequence_rows)
        .values(&rows_of_the_sequences())
        .await
        .unwrap();

    slugs_in_sequence(&db).await;
    optional_null_checks_in_sequence(&db).await;
    json_and_arrays_in_sequence(&db).await;
    lists_of_every_length(&db).await;
    limits_and_offsets_in_sequence(&db).await;
    one_filter_in_two_orders(&db).await;
}

/// Drizzle's custom type `lowered`, which gives SQL for some values. A type here
/// always gives a value, so the SQL comes from a function.
fn lowered(value: &str) -> Expr<String, SequenceRowTable> {
    match value.strip_prefix("raw:") {
        Some(raw) => sql!(String, "lower({})", raw),
        None => sql!(String, "{}", value),
    }
}

async fn slugs_in_sequence(db: &Database) {
    for value in every_order(&["s1", "raw:S2", "s3", "raw:S4", "missing", "raw:MISSING"]) {
        let slug = value.trim_start_matches("raw:").to_lowercase();
        let equal = eq(sequence_rows.slug, lowered(value));
        let in_list = sql!(
            "{} in ({}, {})",
            sequence_rows.slug,
            lowered(value),
            lowered("raw:S6")
        );

        assert_eq!(
            ids(all_ids(db).where_(equal.clone())).await,
            ids_where(|row| row.slug == slug),
            "{value}"
        );
        assert_eq!(
            ids(all_ids(db).where_(ne(sequence_rows.slug, lowered(value)))).await,
            ids_where(|row| row.slug != slug),
            "{value}"
        );
        assert_eq!(
            ids(all_ids(db).where_(in_list)).await,
            ids_where(|row| row.slug == slug || row.slug == "s6"),
            "{value}"
        );
        assert_eq!(
            ids(all_ids(db)
                .where_(and([gt(sequence_rows.id, 1), equal]))
                .limit(5))
            .await,
            ids_where(|row| row.id > 1 && row.slug == slug),
            "{value}"
        );
    }
}

/// Drizzle's `isNull` and `isNotNull` take a value, and a falsy one means no
/// filter. Here that is `if_`.
async fn optional_null_checks_in_sequence(db: &Database) {
    for filter in every_order(&[true, false]) {
        assert_eq!(
            ids(all_ids(db).where_(is_null(sequence_rows.bio).if_(filter))).await,
            ids_where(|row| !filter || row.bio.is_none()),
            "{filter}"
        );
        assert_eq!(
            ids(all_ids(db).where_(and([
                lte(sequence_rows.id, 5),
                is_not_null(sequence_rows.bio).if_(filter),
            ])))
            .await,
            ids_where(|row| row.id <= 5 && (!filter || row.bio.is_some())),
            "{filter}"
        );
    }
}

/// JSON values that differ deep inside, and arrays of other lengths.
async fn json_and_arrays_in_sequence(db: &Database) {
    for SequenceRow { id, meta, tags, .. } in every_order(&rows_of_the_sequences()) {
        assert_eq!(
            ids(all_ids(db).where_(eq(sequence_rows.meta, meta.clone()))).await,
            [id]
        );
        assert_eq!(
            ids(all_ids(db).where_(and([ne(sequence_rows.meta, meta), gt(sequence_rows.id, 0)])))
                .await,
            ids_where(|row| row.id != id)
        );
        assert_eq!(
            ids(all_ids(db).where_(eq(sequence_rows.tags, tags.clone()))).await,
            [id]
        );
        assert_eq!(
            ids(all_ids(db).where_(array_contains(sequence_rows.tags, tags.clone()))).await,
            ids_where(|row| tags.iter().all(|tag| row.tags.contains(tag)))
        );
        assert_eq!(
            ids(all_ids(db).where_(array_overlaps(sequence_rows.tags, tags.clone()))).await,
            ids_where(|row| tags.iter().any(|tag| row.tags.contains(tag)))
        );
    }
}

async fn lists_of_every_length(db: &Database) {
    for length in [1, 2, 3, 2, 33, 40, 200, 1, 33] {
        assert_eq!(
            ids(all_ids(db).where_(in_array(sequence_rows.id, 1..=length))).await,
            ids_where(|row| row.id <= length),
            "{length}"
        );
        assert_eq!(
            ids(all_ids(db).where_(not_in_array(sequence_rows.id, 1..=length))).await,
            ids_where(|row| row.id > length),
            "{length}"
        );
    }
}

async fn limits_and_offsets_in_sequence(db: &Database) {
    for value in every_order(&[0, 3, 0, 6, 1]) {
        assert_eq!(
            ids(all_ids(db).limit(value)).await,
            ids_where(|row| i64::from(row.id) <= value),
            "{value}"
        );
        assert_eq!(
            ids(all_ids(db).limit(2).offset(value)).await,
            ids_where(|row| (value + 1..=value + 2).contains(&i64::from(row.id))),
            "{value}"
        );
    }
}

async fn one_filter_in_two_orders(db: &Database) {
    for i in [1, 2, 3, 4, 5, 6, 1] {
        let from_i = gte(sequence_rows.id, i);
        let another_slug = ne(sequence_rows.slug, format!("s{i}"));
        let mut expected = ids_where(|row| row.id > i);
        expected.truncate(3);

        assert_eq!(
            ids(all_ids(db)
                .where_(and([from_i.clone(), another_slug.clone()]))
                .limit(3))
            .await,
            expected
        );
        assert_eq!(
            ids(all_ids(db).limit(3).where_(and([another_slug, from_i]))).await,
            expected
        );
    }
}
