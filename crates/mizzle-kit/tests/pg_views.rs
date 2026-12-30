//! Views without options, ported from Drizzle's
//! `drizzle-kit/tests/postgres/pg-views.test.ts`. A struct with `#[table(view)]` is always
//! what Drizzle calls an existing view, until the schema gives it a query.

#![expect(
    dead_code,
    reason = "nothing reads the rows of a view here, only its columns are used"
)]

mod common;
mod migration;

use common::error_of;
use migration::{create, migrate, migrate_with_renames};
use mizzle::prelude::*;
use mizzle::{MaterializedView, Schema, View, define};
use mizzle_kit::Rename;

const NOTHING: [&str; 0] = [];

#[derive(Table)]
#[table(name = "test")]
struct Test {
    #[column(primary_key, sql_type = "serial")]
    id: i32,
}

#[derive(Table)]
#[table(name = "users")]
struct User {
    #[column(primary_key)]
    id: i32,
}

/// The view named `view` of Drizzle's tests.
#[derive(Table)]
#[table(view, name = "view")]
struct TestView {
    id: i32,
}

#[derive(Table)]
#[table(view, name = "some_view")]
struct SomeView {
    id: i32,
}

fn with_test_table() -> Schema {
    Schema::new().table(test)
}

fn with_users() -> Schema {
    Schema::new().table(users)
}

fn every_user() -> Expr<(), mizzle::type_rules::SqlQuery> {
    sql!("SELECT * FROM {}", users)
}

const CREATE_USERS: &str = "CREATE TABLE \"users\" (\n\t\"id\" integer PRIMARY KEY\n);\n";

// drizzle-kit/tests/postgres/pg-views.test.ts:35
#[tokio::test]
async fn create_view() {
    let query = select_distinct(()).from(test);
    let to = with_test_table().view(View::new(view, query));
    assert_eq!(
        migrate(&with_test_table(), &to).await,
        ["CREATE VIEW \"view\" AS (select distinct \"id\" from \"test\");"]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:63
#[tokio::test]
async fn create_table_and_view_1() {
    let to = with_users().view(View::new(some_view, select(()).from(users)));
    assert_eq!(
        create(&to).await,
        [
            CREATE_USERS,
            "CREATE VIEW \"some_view\" AS (select \"id\" from \"users\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:87
#[tokio::test]
async fn create_table_and_view_2() {
    let to = with_users().view(View::new(some_view, every_user()));
    assert_eq!(
        create(&to).await,
        [
            CREATE_USERS,
            "CREATE VIEW \"some_view\" AS (SELECT * FROM \"users\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:183
#[test]
fn create_table_and_view_5() {
    let to = with_users()
        .view(View::new(some_view, every_user()))
        .view(View::new(some_view, every_user()));
    assert_eq!(
        error_of(&to),
        "the schema cannot be migrated:\n\
         - view `public.some_view` has the name of another view or table of the schema"
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:222, :412, :496 and :618, which are the same
// here: a view without a query has no options, and nothing says that it is materialized.
#[tokio::test]
async fn create_view_with_existing_flag() {
    assert_eq!(migrate(&with_users(), &with_users()).await, NOTHING);
    assert_eq!(
        select(()).from(some_view).to_sql().0,
        "select \"id\" from \"some_view\""
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:280
#[tokio::test]
async fn create_table_and_materialized_view_1() {
    let query = select(()).from(users);
    let to = with_users().view(MaterializedView::new(some_view, query));
    assert_eq!(
        create(&to).await,
        [
            CREATE_USERS,
            "CREATE MATERIALIZED VIEW \"some_view\" AS (select \"id\" from \"users\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:304
#[tokio::test]
async fn create_table_and_materialized_view_2() {
    let to = with_users().view(MaterializedView::new(some_view, every_user()));
    assert_eq!(
        create(&to).await,
        [
            CREATE_USERS,
            "CREATE MATERIALIZED VIEW \"some_view\" AS (SELECT * FROM \"users\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:370
#[test]
fn create_table_and_materialized_view_4() {
    let to = with_users()
        .view(MaterializedView::new(some_view, every_user()))
        .view(MaterializedView::new(some_view, every_user()));
    assert_eq!(
        error_of(&to),
        "the schema cannot be migrated:\n\
         - view `public.some_view` has the name of another view or table of the schema"
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:439
#[tokio::test]
async fn drop_view_1() {
    let from = with_users().view(View::new(some_view, every_user()));
    assert_eq!(
        migrate(&from, &with_users()).await,
        ["DROP VIEW \"some_view\";"]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:468
#[tokio::test]
async fn drop_view_2() {
    let from = with_test_table().view(View::new(view, select_distinct(()).from(test)));
    assert_eq!(
        migrate(&from, &with_test_table()).await,
        ["DROP VIEW \"view\";"]
    );
}

#[derive(Table)]
#[table(name = "table")]
struct TableNamedTable {
    #[column(primary_key, sql_type = "serial")]
    id: i32,
}

fn with_table_named_table() -> Schema {
    Schema::new().table(table)
}

// drizzle-kit/tests/postgres/pg-views.test.ts:523. Drizzle inserts the rows after the
// migration.
#[tokio::test]
async fn drop_view_with_data() {
    let query = sql!("SELECT * FROM {}", table);
    let from = with_table_named_table().view(View::new(view, query));
    let (statements, rows) = migration::migrate_rows(
        &from,
        &with_table_named_table(),
        "INSERT INTO \"table\" (\"id\") VALUES (1), (2), (3)",
        "select count(*) from \"table\"",
    )
    .await;
    assert_eq!(statements, ["DROP VIEW \"view\";"]);
    assert_eq!(rows, ["3"]);
}

// drizzle-kit/tests/postgres/pg-views.test.ts:561
#[tokio::test]
async fn drop_materialized_view_1() {
    let from = with_users().view(MaterializedView::new(some_view, every_user()));
    assert_eq!(
        migrate(&from, &with_users()).await,
        ["DROP MATERIALIZED VIEW \"some_view\";"]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:590
#[tokio::test]
async fn drop_materialized_view_2() {
    let query = select_distinct(()).from(test);
    let from = with_test_table().view(MaterializedView::new(view, query));
    assert_eq!(
        migrate(&from, &with_test_table()).await,
        ["DROP MATERIALIZED VIEW \"view\";"]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:645
#[tokio::test]
async fn drop_materialized_view_with_data() {
    let query = sql!("SELECT * FROM {}", table);
    let from = with_table_named_table().view(MaterializedView::new(view, query));
    let (statements, rows) = migration::migrate_rows(
        &from,
        &with_table_named_table(),
        "INSERT INTO \"table\" (\"id\") VALUES (1), (2), (3)",
        "select count(*) from \"table\"",
    )
    .await;
    assert_eq!(statements, ["DROP MATERIALIZED VIEW \"view\";"]);
    assert_eq!(rows, ["3"]);
}

// drizzle-kit/tests/postgres/pg-views.test.ts:676
#[tokio::test]
async fn drop_materialized_view_without_data() {
    let query = sql!("SELECT * FROM {}", table);
    let from = with_table_named_table().view(MaterializedView::new(view, query));
    assert_eq!(
        migrate(&from, &with_table_named_table()).await,
        ["DROP MATERIALIZED VIEW \"view\";"]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:2088
#[tokio::test]
async fn push_view_with_same_name() {
    let every_test = select_distinct(()).from(test);
    let from = with_test_table().view(View::new(view, every_test.clone()));
    let to = with_test_table().view(View::new(view, every_test.where_(eq(test.id, 1))));
    assert_eq!(
        migrate(&from, &to).await,
        [
            "DROP VIEW \"view\";",
            "CREATE VIEW \"view\" AS (select distinct \"id\" from \"test\" where \"test\".\"id\" = 1);",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:2114
#[tokio::test]
async fn push_materialized_view_with_same_name() {
    let every_test = select_distinct(()).from(test);
    let first = every_test.clone().where_(eq(test.id, 1));
    let from = with_test_table().view(MaterializedView::new(view, every_test));
    let to = with_test_table().view(MaterializedView::new(view, first));
    assert_eq!(
        migrate(&from, &to).await,
        [
            "DROP MATERIALIZED VIEW \"view\";",
            "CREATE MATERIALIZED VIEW \"view\" AS (select distinct \"id\" from \"test\" where \"test\".\"id\" = 1);",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:2141
#[tokio::test]
async fn as_in_view_select() {
    #[derive(Table)]
    #[table(name = "user")]
    struct Account {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        email: Option<String>,
        name: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "user_subscription")]
    struct UserSubscription {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        #[column(name = "userId")]
        user_id: Option<i32>,
        status: Option<String>,
    }
    #[derive(Table)]
    #[table(view, name = "user_subscription_view")]
    struct UserSubscriptionView {
        #[column(name = "userId")]
        user_id: i32,
        email: Option<String>,
        name: Option<String>,
        #[column(name = "subscriptionId")]
        subscription_id: Option<i32>,
        status: Option<String>,
    }
    #[derive(Table)]
    #[table(view, name = "user_subscription_view1")]
    struct UserSubscriptionView1 {
        #[column(name = "userId")]
        user_id: i32,
        email: Option<String>,
        name: Option<String>,
        #[column(name = "subscriptionId")]
        subscription_id: Option<i32>,
        status: Option<String>,
    }

    let columns = (
        user.id.as_("userId"),
        user.email,
        user.name,
        user_subscription.id.as_("subscriptionId"),
        user_subscription.status,
    );
    let query = select(columns).from(user).left_join(
        user_subscription,
        sql!(
            "(({} = {}) and ((({} = 'active') or ({} = 'trialing'))))",
            user.id,
            user_subscription.user_id,
            user_subscription.status,
            user_subscription.status
        ),
    );
    let query_1 = select(columns).from(user).left_join(
        user_subscription,
        and([
            eq(user.id, user_subscription.user_id),
            or([
                eq(user_subscription.status, Some("active".to_owned())),
                eq(user_subscription.status, Some("trialing".to_owned())),
            ]),
        ]),
    );
    let to = Schema::new()
        .table(user)
        .table(define(user_subscription).foreign_key(user_subscription.user_id, user.id))
        .view(View::new(user_subscription_view, query))
        .view(View::new(user_subscription_view1, query_1));

    let create_view = |name: &str| {
        format!(
            "CREATE VIEW \"{name}\" AS \
             (select \"user\".\"id\" as \"userId\", \"user\".\"email\", \"user\".\"name\", \"user_subscription\".\"id\" as \"subscriptionId\", \"user_subscription\".\"status\" \
             from \"user\" left join \"user_subscription\" on ((\"user\".\"id\" = \"user_subscription\".\"userId\") \
             and (((\"user_subscription\".\"status\" = 'active') or (\"user_subscription\".\"status\" = 'trialing')))));"
        )
    };
    assert_eq!(
        create(&to).await,
        [
            "CREATE TABLE \"user\" (\n\t\"id\" serial PRIMARY KEY,\n\t\"email\" text,\n\t\"name\" text\n);\n",
            "CREATE TABLE \"user_subscription\" (\n\t\"id\" serial PRIMARY KEY,\n\t\"userId\" integer,\n\t\"status\" text\n);\n",
            "ALTER TABLE \"user_subscription\" ADD CONSTRAINT \"user_subscription_userId_user_id_fkey\" FOREIGN KEY (\"userId\") REFERENCES \"user\"(\"id\");",
            &create_view("user_subscription_view"),
            &create_view("user_subscription_view1"),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:2227
#[tokio::test]
async fn create_view_with_snake_case() {
    #[derive(Table)]
    #[table(name = "test", ident = snake_case_test)]
    struct SnakeCaseTest {
        #[column(primary_key, sql_type = "serial")]
        test_id: i32,
        test_name: String,
    }
    #[derive(Table)]
    #[table(view, name = "test_view")]
    struct SnakeCaseView {
        #[column(name = "test_id")]
        test_id_1: i32,
        #[column(name = "test_name")]
        test_name_1: String,
    }

    let query = select((snake_case_test.test_id, snake_case_test.test_name)).from(snake_case_test);
    let to = Schema::new()
        .table(snake_case_test)
        .view(View::new(test_view, query));
    assert_eq!(
        create(&to).await,
        [
            "CREATE TABLE \"test\" (\n\t\"test_id\" serial PRIMARY KEY,\n\t\"test_name\" text NOT NULL\n);\n",
            "CREATE VIEW \"test_view\" AS (select \"test_id\", \"test_name\" from \"test\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:2263
#[tokio::test]
async fn create_view_with_camel_case() {
    #[derive(Table)]
    #[table(name = "test", ident = camel_case_test)]
    struct CamelCaseTest {
        #[column(name = "testId", primary_key, sql_type = "serial")]
        test_id: i32,
        #[column(name = "testName")]
        test_name: String,
    }
    #[derive(Table)]
    #[table(view, name = "test_view")]
    struct CamelCaseView {
        #[column(name = "testId")]
        test_id: i32,
        #[column(name = "testName")]
        test_name: String,
    }

    let query = select((camel_case_test.test_id, camel_case_test.test_name)).from(camel_case_test);
    let to = Schema::new()
        .table(camel_case_test)
        .view(View::new(test_view, query));
    assert_eq!(
        create(&to).await,
        [
            "CREATE TABLE \"test\" (\n\t\"testId\" serial PRIMARY KEY,\n\t\"testName\" text NOT NULL\n);\n",
            "CREATE VIEW \"test_view\" AS (select \"testId\", \"testName\" from \"test\");",
        ]
    );
}

#[derive(Table)]
#[table(name = "users", ident = named_users)]
struct NamedUser {
    id: Option<i32>,
    name: Option<String>,
}

#[derive(Table)]
#[table(view, name = "users_view")]
struct NamedUserView {
    id: Option<i32>,
    name: Option<String>,
}

fn with_view_of_named_users() -> Schema {
    Schema::new()
        .table(named_users)
        .view(View::new(users_view, select(()).from(named_users)))
}

// drizzle-kit/tests/postgres/pg-views.test.ts:2297
#[tokio::test]
async fn drop_column_referenced_by_a_view() {
    #[derive(Table)]
    #[table(name = "users", ident = users2)]
    struct User2 {
        id: Option<i32>,
    }
    #[derive(Table)]
    #[table(view, name = "users_view", ident = users_view2)]
    struct UserView2 {
        id: Option<i32>,
    }

    let to = Schema::new()
        .table(users2)
        .view(View::new(users_view2, select(()).from(users2)));
    assert_eq!(
        migrate(&with_view_of_named_users(), &to).await,
        [
            "DROP VIEW \"users_view\";",
            "ALTER TABLE \"users\" DROP COLUMN \"name\";",
            "CREATE VIEW \"users_view\" AS (select \"id\" from \"users\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:2324
#[tokio::test]
async fn rename_column_referenced_in_view() {
    #[derive(Table)]
    #[table(name = "users", ident = users2)]
    struct User2 {
        id2: Option<i32>,
        name2: Option<String>,
    }
    #[derive(Table)]
    #[table(view, name = "users_view", ident = users_view2)]
    struct UserView2 {
        id2: Option<i32>,
        name2: Option<String>,
    }

    let to = Schema::new()
        .table(users2)
        .view(View::new(users_view2, select(()).from(users2)));
    let renames = [
        Rename::column("public.users.name", "name2"),
        Rename::column("public.users.id", "id2"),
    ];
    assert_eq!(
        migrate_with_renames(&with_view_of_named_users(), &to, &renames).await,
        [
            "DROP VIEW \"users_view\";",
            "ALTER TABLE \"users\" RENAME COLUMN \"name\" TO \"name2\";",
            "ALTER TABLE \"users\" RENAME COLUMN \"id\" TO \"id2\";",
            "CREATE VIEW \"users_view\" AS (select \"id2\", \"name2\" from \"users\");",
        ]
    );
}

#[derive(Table)]
#[table(name = "table1")]
struct Table1 {
    col1: Option<i32>,
    col2: Option<i32>,
    col3: Option<i32>,
}

#[derive(Table)]
#[table(view, name = "accountBalancesPM")]
#[table(ident = account_balances_pm)]
struct AccountBalancePm {
    col1: Option<i32>,
    col2: Option<i32>,
    col3: Option<i32>,
}

#[derive(Table)]
#[table(view, name = "accountBalances", ident = account_balances)]
struct AccountBalance {
    #[column(name = "col1")]
    account_id: Option<i32>,
}

const CREATE_TABLE1: &str =
    "CREATE TABLE \"table1\" (\n\t\"col1\" integer,\n\t\"col2\" integer,\n\t\"col3\" integer\n);\n";

// drizzle-kit/tests/postgres/pg-views.test.ts:2352
#[tokio::test]
async fn create_2_dependent_materialized_views() {
    let balances = select((account_balances_pm.col1,)).from(account_balances_pm);
    let to = Schema::new()
        .table(table1)
        .view(MaterializedView::new(account_balances, balances))
        .view(MaterializedView::new(
            account_balances_pm,
            select((table1.col1, table1.col2, table1.col3)).from(table1),
        ));
    assert_eq!(
        create(&to).await,
        [
            CREATE_TABLE1,
            "CREATE MATERIALIZED VIEW \"accountBalancesPM\" AS (select \"col1\", \"col2\", \"col3\" from \"table1\");",
            "CREATE MATERIALIZED VIEW \"accountBalances\" AS (select \"col1\" from \"accountBalancesPM\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:2396
#[tokio::test]
async fn create_2_dependent_views() {
    let balances = select((account_balances_pm.col1,)).from(account_balances_pm);
    let to = Schema::new()
        .table(table1)
        .view(View::new(account_balances, balances))
        .view(View::new(
            account_balances_pm,
            select((table1.col1, table1.col2, table1.col3)).from(table1),
        ));
    assert_eq!(
        create(&to).await,
        [
            CREATE_TABLE1,
            "CREATE VIEW \"accountBalancesPM\" AS (select \"col1\", \"col2\", \"col3\" from \"table1\");",
            "CREATE VIEW \"accountBalances\" AS (select \"col1\" from \"accountBalancesPM\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:2441
#[tokio::test]
async fn issue_no_4181() {
    #[derive(Table)]
    #[table(name = "test1")]
    struct Test1 {
        #[column(primary_key, sql_type = "serial")]
        test_id: i32,
        test_name: String,
    }
    #[derive(Table)]
    #[table(view, name = "test_view1")]
    struct TestView1 {
        test_id: i32,
        test_name: String,
    }

    let query = select((test1.test_id, test1.test_name)).from(test1);
    let to = Schema::new()
        .table(test1)
        .view(View::new(test_view1, query));
    assert_eq!(
        create(&to).await,
        [
            "CREATE TABLE \"test1\" (\n\t\"test_id\" serial PRIMARY KEY,\n\t\"test_name\" text NOT NULL\n);\n",
            "CREATE VIEW \"test_view1\" AS (select \"test_id\", \"test_name\" from \"test1\");",
        ]
    );
}

#[derive(Table)]
#[table(name = "t")]
struct T {
    id: Option<i32>,
}

// drizzle-kit/tests/postgres/pg-views.test.ts:2472, with the table `t` of the tests below.
#[tokio::test]
async fn issue_no_6176() {
    #[derive(Table)]
    #[table(view, name = "mat_user")]
    struct MatUser {
        id: Option<i32>,
    }
    #[derive(Table)]
    #[table(view, name = "user_view")]
    struct UserView {
        id: Option<i32>,
    }

    let from = Schema::new()
        .table(t)
        .view(View::new(mat_user, select(()).from(t)));
    let to = Schema::new()
        .table(t)
        .view(MaterializedView::new(mat_user, select(()).from(t)))
        .view(View::new(user_view, select(()).from(mat_user)));
    assert_eq!(
        migrate(&from, &to).await,
        [
            "DROP VIEW \"mat_user\";",
            "CREATE MATERIALIZED VIEW \"mat_user\" AS (select \"id\" from \"t\");",
            "CREATE VIEW \"user_view\" AS (select \"id\" from \"mat_user\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:2500. Drizzle skips it, because its migration
// fails, and expects no statements that could run.
#[tokio::test]
async fn issue_no_6194() {
    #[derive(Table)]
    #[table(name = "access_logs", ident = old_access_logs)]
    struct OldAccessLog {
        #[column(primary_key, generated_always_as_identity)]
        id: i32,
        #[column(sql_type = "timestamp", default = sql!("now()"))]
        accessed_at: String,
    }
    #[derive(Table)]
    #[table(name = "access_logs")]
    struct AccessLog {
        #[column(primary_key, generated_always_as_identity)]
        id: i32,
        #[column(sql_type = "timestamp with time zone", default = sql!("now()"))]
        accessed_at: String,
    }
    #[derive(Table)]
    #[table(view, name = "even_access_logs")]
    struct EvenAccessLog {
        id: i32,
        accessed_at: String,
    }

    let old_query = select(())
        .from(old_access_logs)
        .where_(sql!("{} % 2 = 0", old_access_logs.id));
    let query = select(())
        .from(access_logs)
        .where_(sql!("{} % 2 = 0", access_logs.id));
    let from = Schema::new()
        .table(old_access_logs)
        .view(View::new(even_access_logs, old_query));
    let to = Schema::new()
        .table(access_logs)
        .view(View::new(even_access_logs, query));
    let statements = migrate(&from, &to).await;
    assert_eq!(statements[0], "DROP VIEW \"even_access_logs\";");
    assert!(
        statements[1..]
            .iter()
            .any(|sql| sql.contains("SET DATA TYPE timestamp with time zone"))
    );
    assert_eq!(
        statements[statements.len() - 1],
        "CREATE VIEW \"even_access_logs\" AS (select \"id\", \"accessed_at\" from \"access_logs\" where \"access_logs\".\"id\" % 2 = 0);"
    );
}

/// The views of Drizzle's tests for the order, each with the column of `t`.
macro_rules! views_with_an_id {
    ($($name:literal $row:ident),+) => {
        $(
            #[derive(Table)]
            #[table(view, name = $name)]
            struct $row {
                id: Option<i32>,
            }
        )+
    };
}

views_with_an_id!("z_base" ZBase, "y1" Y1, "x2" X2, "w3" W3, "v1" V1, "v2" V2, "v_new" VNew);

// drizzle-kit/tests/postgres/pg-views.test.ts:2534
#[tokio::test]
async fn topological_sort_test_deep_view_chain_recreate_is_created_in_dependency_order() {
    let every_id = || select((t.id,)).from(t);
    let from = Schema::new()
        .table(t)
        .view(View::new(z_base, every_id()))
        .view(View::new(y1, every_id()))
        .view(View::new(x2, every_id()))
        .view(View::new(w3, every_id()));
    let to = Schema::new()
        .table(t)
        .view(MaterializedView::new(y1, select((z_base.id,)).from(z_base)))
        .view(MaterializedView::new(z_base, every_id()))
        .view(MaterializedView::new(x2, select((y1.id,)).from(y1)))
        .view(MaterializedView::new(w3, select((x2.id,)).from(x2)));
    assert_eq!(
        migrate(&from, &to).await,
        [
            "DROP VIEW \"w3\";",
            "DROP VIEW \"x2\";",
            "DROP VIEW \"y1\";",
            "DROP VIEW \"z_base\";",
            "CREATE MATERIALIZED VIEW \"z_base\" AS (select \"id\" from \"t\");",
            "CREATE MATERIALIZED VIEW \"y1\" AS (select \"id\" from \"z_base\");",
            "CREATE MATERIALIZED VIEW \"x2\" AS (select \"id\" from \"y1\");",
            "CREATE MATERIALIZED VIEW \"w3\" AS (select \"id\" from \"x2\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:2572
#[tokio::test]
async fn topological_sort_test_existing_view_starts_reading_a_new_view() {
    let from = Schema::new()
        .table(t)
        .view(View::new(v2, select(()).from(t)));
    let to = Schema::new()
        .table(t)
        .view(View::new(v2, select(()).from(v_new)))
        .view(View::new(v_new, select(()).from(t)));
    assert_eq!(
        migrate(&from, &to).await,
        [
            "DROP VIEW \"v2\";",
            "CREATE VIEW \"v_new\" AS (select \"id\" from \"t\");",
            "CREATE VIEW \"v2\" AS (select \"id\" from \"v_new\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:2597, which Drizzle skips.
#[tokio::test]
async fn topological_sort_test_recreate_view_that_another_view_depends_on() {
    let v2_reads_v1 = || View::new(v2, select(()).from(v1));
    let from = Schema::new()
        .table(t)
        .view(View::new(v1, select(()).from(t)))
        .view(v2_reads_v1());
    let to = Schema::new()
        .table(t)
        .view(View::new(v1, select(()).from(t).where_(gt(t.id, Some(0)))))
        .view(v2_reads_v1());
    assert_eq!(
        migrate(&from, &to).await,
        [
            "DROP VIEW \"v2\";",
            "DROP VIEW \"v1\";",
            "CREATE VIEW \"v1\" AS (select \"id\" from \"t\" where \"t\".\"id\" > 0);",
            "CREATE VIEW \"v2\" AS (select \"id\" from \"v1\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:2627, which Drizzle skips.
#[tokio::test]
async fn topological_sort_test_drop_2_dependent_views() {
    let from = Schema::new()
        .table(t)
        .view(View::new(v1, select(()).from(t)))
        .view(View::new(v2, select(()).from(v1)));
    assert_eq!(
        migrate(&from, &Schema::new().table(t)).await,
        ["DROP VIEW \"v2\";", "DROP VIEW \"v1\";"]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:1948
#[tokio::test]
async fn drop_materialized_view_with_data_in_a_renamed_schema() {
    #[derive(Table)]
    #[table(schema = "before", name = "users", ident = users_before)]
    struct UserBefore {
        #[column(primary_key)]
        id: i32,
    }
    #[derive(Table)]
    #[table(schema = "after", name = "users", ident = users_after)]
    struct UserAfter {
        #[column(primary_key)]
        id: i32,
    }
    #[derive(Table)]
    #[table(view, schema = "before", name = "view", ident = view_before)]
    struct ViewBefore {
        id: i32,
    }

    let query = sql!("SELECT \"id\" FROM \"before\".\"users\"");
    let from = Schema::new()
        .table(users_before)
        .view(MaterializedView::new(view_before, query));
    let to = Schema::new().table(users_after);
    assert_eq!(
        migrate_with_renames(&from, &to, &[Rename::schema("before", "after")]).await,
        [
            "ALTER SCHEMA \"before\" RENAME TO \"after\";\n",
            "DROP MATERIALIZED VIEW \"after\".\"view\";",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:2041
#[tokio::test]
async fn drop_materialized_view_with_data_when_a_renamed_table_takes_its_name() {
    #[derive(Table)]
    #[table(name = "accounts")]
    struct Account {
        #[column(primary_key)]
        id: i32,
    }
    #[derive(Table)]
    #[table(view, name = "report", ident = report_view)]
    struct ReportView {
        id: i32,
    }
    #[derive(Table)]
    #[table(name = "report")]
    struct Report {
        #[column(primary_key)]
        id: i32,
    }

    let query = sql!("SELECT \"id\" FROM \"users\"");
    let from = with_users()
        .table(accounts)
        .view(MaterializedView::new(report_view, query));
    let to = with_users().table(report);
    assert_eq!(
        migrate_with_renames(&from, &to, &[Rename::table("public.accounts", "report")]).await,
        [
            "DROP MATERIALIZED VIEW \"report\";",
            "ALTER TABLE \"accounts\" RENAME TO \"report\";",
        ]
    );
}
