//! The options of views, ported from Drizzle's
//! `drizzle-kit/tests/postgres/pg-views.test.ts`. Views without options are in `pg_views.rs`.
//!
//! In Drizzle an existing view can have options, which its migrations ignore. Here it has
//! none, because options belong to the query in the schema. So the tests with an existing
//! view on both sides, which expect no statement, are one test here.

#![expect(
    dead_code,
    reason = "nothing reads the rows of a view here, only its columns are used"
)]

mod migration;

use migration::{create, migrate};
use mizzle::prelude::*;
use mizzle::type_rules::SqlQuery;
use mizzle::{
    CheckOption, MaterializedView, Schema, StorageParameters, VacuumIndexCleanup, View, ViewOptions,
};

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

#[derive(Table)]
#[table(view, name = "some_view1")]
struct SomeView1 {
    id: i32,
}

#[derive(Table)]
#[table(view, name = "some_view2")]
struct SomeView2 {
    id: i32,
}

const CREATE_USERS: &str = "CREATE TABLE \"users\" (\n\t\"id\" integer PRIMARY KEY\n);\n";

fn with_test_table() -> Schema {
    Schema::new().table(test)
}

fn with_users() -> Schema {
    Schema::new().table(users)
}

fn every_user() -> Expr<(), SqlQuery> {
    sql!("SELECT * FROM {}", users)
}

/// `some_view` with every user.
fn view_of_users(options: ViewOptions) -> Schema {
    with_users().view(View::new(some_view, select(()).from(users)).with(options))
}

/// The materialized `some_view` with every user.
fn materialized_users() -> MaterializedView {
    MaterializedView::new(some_view, select(()).from(users))
}

fn vacuum_cost_limit() -> StorageParameters {
    StorageParameters {
        autovacuum_vacuum_cost_limit: Some(1),
        ..StorageParameters::default()
    }
}

/// The materialized `some_view` with a query that Drizzle writes as text.
fn materialized_text(query: Expr<(), SqlQuery>) -> MaterializedView {
    MaterializedView::new(some_view, query).with(vacuum_cost_limit())
}

fn local_check() -> ViewOptions {
    ViewOptions {
        check_option: Some(CheckOption::Local),
        security_barrier: Some(false),
        security_invoker: Some(true),
    }
}

fn cascaded_check() -> ViewOptions {
    ViewOptions {
        check_option: Some(CheckOption::Cascaded),
        security_barrier: Some(true),
        security_invoker: Some(false),
    }
}

// drizzle-kit/tests/postgres/pg-views.test.ts:111
#[tokio::test]
async fn create_table_and_view_3() {
    let to = with_users()
        .view(View::new(some_view1, every_user()).with(local_check()))
        .view(View::new(some_view2, select(()).from(users)).with(cascaded_check()));
    assert_eq!(
        create(&to).await,
        [
            CREATE_USERS,
            "CREATE VIEW \"some_view1\" WITH (check_option = local, security_barrier = false, security_invoker = true) AS (SELECT * FROM \"users\");",
            "CREATE VIEW \"some_view2\" WITH (check_option = cascaded, security_barrier = true, security_invoker = false) AS (select \"id\" from \"users\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:145
#[tokio::test]
async fn create_table_and_view_4() {
    #[derive(Table)]
    #[table(schema = "new_schema", name = "users", ident = new_users)]
    struct NewUser {
        #[column(primary_key)]
        id: i32,
    }
    #[derive(Table)]
    #[table(view, schema = "new_schema", name = "some_view1", ident = new_view1)]
    struct NewView1 {
        id: i32,
    }
    #[derive(Table)]
    #[table(view, schema = "new_schema", name = "some_view2", ident = new_view2)]
    struct NewView2 {
        id: i32,
    }

    let every_new_user = sql!("SELECT * FROM {}", new_users);
    let to = Schema::new()
        .table(new_users)
        .view(View::new(new_view1, every_new_user).with(local_check()))
        .view(View::new(new_view2, select(()).from(new_users)).with(cascaded_check()));
    assert_eq!(
        create(&to).await,
        [
            "CREATE SCHEMA \"new_schema\";\n",
            "CREATE TABLE \"new_schema\".\"users\" (\n\t\"id\" integer PRIMARY KEY\n);\n",
            "CREATE VIEW \"new_schema\".\"some_view1\" WITH (check_option = local, security_barrier = false, security_invoker = true) AS (SELECT * FROM \"new_schema\".\"users\");",
            "CREATE VIEW \"new_schema\".\"some_view2\" WITH (check_option = cascaded, security_barrier = true, security_invoker = false) AS (select \"id\" from \"new_schema\".\"users\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:198
#[tokio::test]
async fn create_table_and_view_6() {
    let options = ViewOptions {
        check_option: Some(CheckOption::Cascaded),
        ..ViewOptions::default()
    };
    let to = with_users().view(View::new(some_view, every_user()).with(options));
    assert_eq!(
        create(&to).await,
        [
            CREATE_USERS,
            "CREATE VIEW \"some_view\" WITH (check_option = cascaded) AS (SELECT * FROM \"users\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:249
#[tokio::test]
async fn create_materialized_view() {
    let query = select_distinct(()).from(test);
    let new = MaterializedView::new(view, query)
        .with_no_data()
        .using("drizzle_heap");
    assert_eq!(
        migrate(&with_test_table(), &with_test_table().view(new)).await,
        [
            "CREATE MATERIALIZED VIEW \"view\" USING \"drizzle_heap\" AS (select distinct \"id\" from \"test\") WITH NO DATA;"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:328. Drizzle does not quote the tablespace here,
// only when it changes, so its migration fails for a name with a capital letter.
#[tokio::test]
async fn create_table_and_materialized_view_3() {
    let parameters = StorageParameters {
        autovacuum_enabled: Some(true),
        autovacuum_freeze_max_age: Some(1_000_000),
        autovacuum_freeze_min_age: Some(1_000_000),
        autovacuum_freeze_table_age: Some(1),
        autovacuum_multixact_freeze_max_age: Some(1_000_000),
        autovacuum_multixact_freeze_min_age: Some(1_000_000),
        autovacuum_multixact_freeze_table_age: Some(1_000_000),
        autovacuum_vacuum_cost_delay: Some(1.0),
        autovacuum_vacuum_cost_limit: Some(1),
        autovacuum_vacuum_scale_factor: Some(1.0),
        autovacuum_vacuum_threshold: Some(1),
        fillfactor: Some(10),
        log_autovacuum_min_duration: Some(1),
        parallel_workers: Some(1),
        toast_tuple_target: Some(128),
        user_catalog_table: Some(true),
        vacuum_index_cleanup: Some(VacuumIndexCleanup::Off),
        vacuum_truncate: Some(false),
    };
    let with_options = MaterializedView::new(some_view2, select(()).from(users))
        .tablespace("pg_default")
        .using("drizzle_heap")
        .with_no_data()
        .with(parameters);
    let to = with_users()
        .view(MaterializedView::new(some_view1, every_user()))
        .view(with_options);
    assert_eq!(
        create(&to).await,
        [
            CREATE_USERS,
            "CREATE MATERIALIZED VIEW \"some_view1\" AS (SELECT * FROM \"users\");",
            "CREATE MATERIALIZED VIEW \"some_view2\" USING \"drizzle_heap\" WITH (autovacuum_enabled = true, autovacuum_freeze_max_age = 1000000, autovacuum_freeze_min_age = 1000000, autovacuum_freeze_table_age = 1, autovacuum_multixact_freeze_max_age = 1000000, autovacuum_multixact_freeze_min_age = 1000000, autovacuum_multixact_freeze_table_age = 1000000, autovacuum_vacuum_cost_delay = 1, autovacuum_vacuum_cost_limit = 1, autovacuum_vacuum_scale_factor = 1, autovacuum_vacuum_threshold = 1, fillfactor = 10, log_autovacuum_min_duration = 1, parallel_workers = 1, toast_tuple_target = 128, user_catalog_table = true, vacuum_index_cleanup = off, vacuum_truncate = false) TABLESPACE \"pg_default\" AS (select \"id\" from \"users\") WITH NO DATA;",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:386
#[tokio::test]
async fn create_table_and_materialized_view_5() {
    let parameters = StorageParameters {
        autovacuum_freeze_min_age: Some(14),
        ..StorageParameters::default()
    };
    let to = with_users().view(MaterializedView::new(some_view, every_user()).with(parameters));
    assert_eq!(
        create(&to).await,
        [
            CREATE_USERS,
            "CREATE MATERIALIZED VIEW \"some_view\" WITH (autovacuum_freeze_min_age = 14) AS (SELECT * FROM \"users\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:949, :1095, :1181, :1239, :1299, :1359, :1489
// and :1560
#[tokio::test]
async fn alter_option_in_view_with_existing_flag() {
    assert_eq!(migrate(&with_users(), &with_users()).await, NOTHING);
    assert_eq!(
        select(()).from(some_view).to_sql().0,
        "select \"id\" from \"some_view\""
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:917
#[tokio::test]
async fn add_with_option_to_view_1() {
    let from = view_of_users(ViewOptions::default());
    let to = view_of_users(ViewOptions {
        check_option: Some(CheckOption::Cascaded),
        security_barrier: Some(true),
        security_invoker: None,
    });
    assert_eq!(
        migrate(&from, &to).await,
        ["ALTER VIEW \"some_view\" SET (check_option = cascaded, security_barrier = true);"]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:977
#[tokio::test]
async fn add_with_option_to_materialized_view_1() {
    let parameters = StorageParameters {
        autovacuum_multixact_freeze_max_age: Some(1_000_000),
        ..StorageParameters::default()
    };
    let from = with_users().view(materialized_users());
    let to = with_users().view(materialized_users().with(parameters));
    assert_eq!(
        migrate(&from, &to).await,
        [
            "ALTER MATERIALIZED VIEW \"some_view\" SET (autovacuum_multixact_freeze_max_age = 1000000);"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1006
#[tokio::test]
async fn add_with_option_to_materialized_view_1_2() {
    let from = with_users().view(materialized_users());
    let to = with_users().view(materialized_users().tablespace("pg_default"));
    assert_eq!(
        migrate(&from, &to).await,
        ["ALTER MATERIALIZED VIEW \"some_view\" SET TABLESPACE \"pg_default\";"]
    );
}

/// The materialized `view` with the ids of `test`.
fn materialized_test(parameters: StorageParameters) -> Schema {
    let query = select_distinct(()).from(test);
    with_test_table().view(MaterializedView::new(view, query).with(parameters))
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1033
#[tokio::test]
async fn add_with_options_for_materialized_view_2() {
    let from = materialized_test(StorageParameters::default());
    let to = materialized_test(StorageParameters {
        autovacuum_freeze_table_age: Some(1),
        autovacuum_enabled: Some(false),
        ..StorageParameters::default()
    });
    assert_eq!(
        migrate(&from, &to).await,
        [
            "ALTER MATERIALIZED VIEW \"view\" SET (autovacuum_enabled = false, autovacuum_freeze_table_age = 1);"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1064
#[tokio::test]
async fn add_with_options_for_materialized_view_3() {
    let from = materialized_test(StorageParameters::default());
    let to = materialized_test(StorageParameters {
        autovacuum_vacuum_cost_delay: Some(100.0),
        vacuum_truncate: Some(false),
        ..StorageParameters::default()
    });
    assert_eq!(
        migrate(&from, &to).await,
        [
            "ALTER MATERIALIZED VIEW \"view\" SET (autovacuum_vacuum_cost_delay = 100, vacuum_truncate = false);"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1123
#[tokio::test]
async fn add_with_options_to_materialized_view_with_existing_flag_2() {
    let query = sql!("SELECT id FROM \"test\"");
    let from = with_test_table().view(MaterializedView::new(view, query));
    assert_eq!(
        migrate(&from, &with_test_table()).await,
        ["DROP MATERIALIZED VIEW \"view\";"]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1149
#[tokio::test]
async fn drop_with_option_from_view_1() {
    let from = view_of_users(ViewOptions {
        check_option: Some(CheckOption::Cascaded),
        security_barrier: Some(true),
        security_invoker: Some(true),
    });
    let to = view_of_users(ViewOptions::default());
    assert_eq!(
        migrate(&from, &to).await,
        ["ALTER VIEW \"some_view\" RESET (check_option, security_barrier, security_invoker);"]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1210
#[tokio::test]
async fn drop_with_option_from_materialized_view_1() {
    let parameters = StorageParameters {
        autovacuum_enabled: Some(true),
        autovacuum_freeze_max_age: Some(1_000_000),
        ..StorageParameters::default()
    };
    let from = with_users().view(materialized_users().with(parameters));
    let to = with_users().view(materialized_users());
    assert_eq!(
        migrate(&from, &to).await,
        [
            "ALTER MATERIALIZED VIEW \"some_view\" RESET (autovacuum_enabled, autovacuum_freeze_max_age);"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1267
#[tokio::test]
async fn alter_with_option_in_view_1() {
    let barrier = ViewOptions {
        security_barrier: Some(true),
        ..ViewOptions::default()
    };
    let from = view_of_users(ViewOptions {
        security_invoker: Some(true),
        ..barrier
    });
    assert_eq!(
        migrate(&from, &view_of_users(barrier)).await,
        ["ALTER VIEW \"some_view\" RESET (security_invoker);"]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1327
#[tokio::test]
async fn alter_with_option_in_materialized_view_1() {
    let enabled = StorageParameters {
        autovacuum_enabled: Some(true),
        ..StorageParameters::default()
    };
    let with_scale_factor = StorageParameters {
        autovacuum_vacuum_scale_factor: Some(1.0),
        ..enabled
    };
    let from = with_users().view(materialized_users().with(with_scale_factor));
    let to = with_users().view(materialized_users().with(enabled));
    assert_eq!(
        migrate(&from, &to).await,
        ["ALTER MATERIALIZED VIEW \"some_view\" RESET (autovacuum_vacuum_scale_factor);"]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1388
#[tokio::test]
async fn alter_with_option_in_view_2() {
    let schema = |check_option| {
        let query = select(()).from(users).where_(gt(users.id, 10));
        with_users().view(View::new(some_view, query).with(ViewOptions {
            check_option: Some(check_option),
            security_barrier: Some(true),
            security_invoker: Some(true),
        }))
    };
    assert_eq!(
        migrate(&schema(CheckOption::Local), &schema(CheckOption::Cascaded)).await,
        ["ALTER VIEW \"some_view\" SET (check_option = cascaded);"]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1419
#[tokio::test]
async fn alter_with_option_in_materialized_view_2() {
    let schema = |enabled| {
        with_users().view(materialized_users().with(StorageParameters {
            autovacuum_enabled: Some(enabled),
            fillfactor: Some(10),
            ..StorageParameters::default()
        }))
    };
    assert_eq!(
        migrate(&schema(true), &schema(false)).await,
        ["ALTER MATERIALIZED VIEW \"some_view\" SET (autovacuum_enabled = false);"]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1450
#[tokio::test]
async fn alter_view_as_value() {
    let schema = |query: Expr<(), SqlQuery>| {
        with_users().view(View::new(some_view, query).with(ViewOptions {
            check_option: Some(CheckOption::Local),
            security_barrier: Some(true),
            security_invoker: Some(true),
        }))
    };
    let from = schema(sql!("select * from users where id > 100"));
    let to = schema(sql!("select * from users where id > 101"));
    assert_eq!(
        migrate(&from, &to).await,
        [
            "DROP VIEW \"some_view\";",
            "CREATE VIEW \"some_view\" WITH (check_option = local, security_barrier = true, security_invoker = true) AS (select * from users where id > 101);",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1525
#[tokio::test]
async fn alter_materialized_view_as_value() {
    let from = with_users().view(materialized_text(sql!("SELECT '123'")));
    let to = with_users().view(materialized_text(sql!("SELECT '1234'")));
    assert_eq!(
        migrate(&from, &to).await,
        [
            "DROP MATERIALIZED VIEW \"some_view\";",
            "CREATE MATERIALIZED VIEW \"some_view\" WITH (autovacuum_vacuum_cost_limit = 1) AS (SELECT '1234');",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1592
#[tokio::test]
async fn drop_existing_flag() {
    let to = with_users().view(materialized_text(sql!("SELECT 'asd'")));
    assert_eq!(
        migrate(&with_users(), &to).await,
        [
            "CREATE MATERIALIZED VIEW \"some_view\" WITH (autovacuum_vacuum_cost_limit = 1) AS (SELECT 'asd');"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1626 and :1660, which are the same, and :1694
#[tokio::test]
async fn alter_set_and_drop_tablespace_materialize() {
    let without = with_users().view(materialized_text(sql!("SELECT 'asd'")));
    let with = with_users().view(materialized_text(sql!("SELECT 'asd'")).tablespace("pg_default"));
    let set_tablespace = ["ALTER MATERIALIZED VIEW \"some_view\" SET TABLESPACE \"pg_default\";"];
    assert_eq!(migrate(&without, &with).await, set_tablespace);
    assert_eq!(migrate(&with, &without).await, set_tablespace);
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1760
#[tokio::test]
async fn drop_existing_materialized() {
    let parameters = StorageParameters {
        autovacuum_freeze_min_age: Some(1),
        ..vacuum_cost_limit()
    };
    let query = sql!("SELECT * FROM users WHERE id > 100");
    let new = MaterializedView::new(view, query)
        .with(parameters)
        .with_no_data();
    assert_eq!(
        migrate(&with_users(), &with_users().view(new)).await,
        [
            "CREATE MATERIALIZED VIEW \"view\" WITH (autovacuum_freeze_min_age = 1, autovacuum_vacuum_cost_limit = 1) AS (SELECT * FROM users WHERE id > 100) WITH NO DATA;"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1823
#[tokio::test]
async fn alter_using_materialize() {
    let schema = |method| {
        let new = materialized_text(sql!("SELECT 1"));
        with_users().view(new.tablespace("pg_default").using(method))
    };
    assert_eq!(
        migrate(&schema("heap"), &schema("drizzle_heap")).await,
        ["ALTER MATERIALIZED VIEW \"some_view\" SET ACCESS METHOD \"drizzle_heap\";"]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1859 and :1893
#[tokio::test]
async fn set_and_drop_using_materialize() {
    let without = with_users().view(materialized_text(sql!("SELECT 'asd'")));
    let with = with_users().view(materialized_text(sql!("SELECT 'asd'")).using("drizzle_heap"));
    assert_eq!(
        migrate(&without, &with).await,
        ["ALTER MATERIALIZED VIEW \"some_view\" SET ACCESS METHOD \"drizzle_heap\";"]
    );
    assert_eq!(
        migrate(&with, &without).await,
        ["ALTER MATERIALIZED VIEW \"some_view\" SET ACCESS METHOD \"heap\";"]
    );
}
