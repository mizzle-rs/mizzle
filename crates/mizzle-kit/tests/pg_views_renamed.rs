//! Renaming views and moving them to another Postgres schema, ported from Drizzle's
//! `drizzle-kit/tests/postgres/pg-views.test.ts`. `Keep` keeps the Postgres schema that
//! Drizzle lists on its own.

#![expect(
    clippy::unwrap_used,
    dead_code,
    reason = "test helpers fail the test loudly, and nothing reads the rows of a view here"
)]

mod migration;

use migration::{migrate, migrate_rows_with_renames, migrate_with_renames, snapshot};
use mizzle::prelude::*;
use mizzle::type_rules::SqlQuery;
use mizzle::{CheckOption, MaterializedView, Schema, StorageParameters, View, ViewOptions};
use mizzle_kit::Rename;

const NOTHING: [&str; 0] = [];

#[derive(Table)]
#[table(name = "users")]
struct User {
    #[column(sql_type = "serial")]
    id: i32,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_key)]
struct UserWithKey {
    #[column(primary_key)]
    id: i32,
}

#[derive(Table)]
#[table(schema = "my_schema", name = "keep")]
struct Keep {
    id: i32,
}

#[derive(Table)]
#[table(view, name = "some_view")]
struct SomeView {
    id: i32,
}

#[derive(Table)]
#[table(view, name = "new_some_view")]
struct NewSomeView {
    id: i32,
}

#[derive(Table)]
#[table(view, schema = "new_schema", name = "some_view", ident = view_in_new_schema)]
struct ViewInNewSchema {
    id: i32,
}

#[derive(Table)]
#[table(view, schema = "my_schema", name = "some_view", ident = view_in_my_schema)]
struct ViewInMySchema {
    id: i32,
}

#[derive(Table)]
#[table(view, schema = "my_schema", name = "new_view")]
struct NewView {
    id: i32,
}

const CASCADED: ViewOptions = ViewOptions {
    check_option: Some(CheckOption::Cascaded),
    security_barrier: None,
    security_invoker: None,
};

fn with_users() -> Schema {
    Schema::new().table(users)
}

fn every_user() -> Expr<(), SqlQuery> {
    sql!("SELECT * FROM {}", users)
}

fn one_for_each_user() -> Expr<(), SqlQuery> {
    sql!("SELECT 1 AS \"id\" FROM {}", users)
}

fn two_for_each_user() -> Expr<(), SqlQuery> {
    sql!("SELECT 2 AS \"id\" FROM {}", users)
}

fn to_new_some_view() -> [Rename; 1] {
    [Rename::view("public.some_view", "new_some_view")]
}

fn to_my_schema() -> [Rename; 1] {
    [Rename::view("public.some_view", "my_schema.some_view")]
}

/// The message for a rename that does not fit.
fn error_of_rename(from: &Schema, to: &Schema, rename: Rename) -> String {
    let error = snapshot(to).after(&snapshot(from), &[rename]);
    error.unwrap_err().to_string()
}

// drizzle-kit/tests/postgres/pg-views.test.ts:707
#[tokio::test]
async fn rename_view_1() {
    let from = with_users().view(View::new(some_view, every_user()));
    let to = with_users().view(View::new(new_some_view, every_user()));
    assert_eq!(
        migrate_with_renames(&from, &to, &to_new_some_view()).await,
        ["ALTER VIEW \"some_view\" RENAME TO \"new_some_view\";"]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:731, :779, :831 and :888. An existing view is not
// in the schema. So the migration is empty, as in Drizzle, but a rename of the view is an error.
// Drizzle also lists the new Postgres schema of the last two, which nothing here does.
#[tokio::test]
async fn rename_view_with_existing_flag() {
    assert_eq!(migrate(&with_users(), &with_users()).await, NOTHING);
    for new_name in ["new_some_view", "new_schema.some_view"] {
        let rename = Rename::view("public.some_view", new_name);
        assert_eq!(
            error_of_rename(&with_users(), &with_users(), rename),
            "cannot rename view `public.some_view`: the last migration has no such view. \
             Write `schema.view`, with the new name of a renamed schema"
        );
    }
}

// drizzle-kit/tests/postgres/pg-views.test.ts:755
#[tokio::test]
async fn rename_materialized_view_1() {
    let from = with_users().view(MaterializedView::new(some_view, every_user()));
    let to = with_users().view(MaterializedView::new(new_some_view, every_user()));
    assert_eq!(
        migrate_with_renames(&from, &to, &to_new_some_view()).await,
        ["ALTER MATERIALIZED VIEW \"some_view\" RENAME TO \"new_some_view\";"]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:803
#[tokio::test]
async fn view_alter_schema() {
    let from = with_users().view(View::new(some_view, every_user()));
    let to = with_users().view(View::new(view_in_new_schema, every_user()));
    let renames = [Rename::view("public.some_view", "new_schema.some_view")];
    assert_eq!(
        migrate_with_renames(&from, &to, &renames).await,
        [
            "CREATE SCHEMA \"new_schema\";\n",
            "ALTER VIEW \"some_view\" SET SCHEMA \"new_schema\";",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:860
#[tokio::test]
async fn view_alter_schema_for_materialized() {
    let from = with_users().view(MaterializedView::new(some_view, every_user()));
    let to = with_users().view(MaterializedView::new(view_in_new_schema, every_user()));
    let renames = [Rename::view("public.some_view", "new_schema.some_view")];
    assert_eq!(
        migrate_with_renames(&from, &to, &renames).await,
        [
            "CREATE SCHEMA \"new_schema\";\n",
            "ALTER MATERIALIZED VIEW \"some_view\" SET SCHEMA \"new_schema\";",
        ]
    );
}

/// A view that gets another name in the code, but no query any more, is dropped. Drizzle does
/// the same when it is told that the view is renamed, which is an error here.
async fn assert_dropped(from: &Schema, to: &Schema, statement: &str) {
    assert_eq!(migrate(from, to).await, [statement]);
    let [rename] = to_new_some_view();
    assert_eq!(
        error_of_rename(from, to, rename),
        "cannot rename view `public.some_view` to `new_some_view`: the schema in the code has no \
         new view of this name"
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1725
#[tokio::test]
async fn set_existing_materialized() {
    let options = StorageParameters {
        autovacuum_vacuum_cost_limit: Some(1),
        ..StorageParameters::default()
    };
    let view = MaterializedView::new(some_view, sql!("SELECT 'asd'"))
        .tablespace("pg_default")
        .with(options);
    let to = Schema::new().table(users_with_key);
    let from = to.clone().view(view);
    assert_dropped(&from, &to, "DROP MATERIALIZED VIEW \"some_view\";").await;
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1792
#[tokio::test]
async fn set_existing() {
    let query = sql!("SELECT * from users where id > 100");
    let to = Schema::new().table(users_with_key);
    let from = (to.clone()).view(View::new(some_view, query).with(CASCADED));
    assert_dropped(&from, &to, "DROP VIEW \"some_view\";").await;
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1924
#[tokio::test]
async fn rename_view_and_alter_view() {
    let from = with_users().view(View::new(some_view, every_user()));
    let to = with_users().view(View::new(new_some_view, every_user()).with(CASCADED));
    assert_eq!(
        migrate_with_renames(&from, &to, &to_new_some_view()).await,
        [
            "ALTER VIEW \"some_view\" RENAME TO \"new_some_view\";",
            "ALTER VIEW \"new_some_view\" SET (check_option = cascaded);",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1951
#[tokio::test]
async fn moved_schema_and_alter_view() {
    let with_keep = || with_users().table(keep);
    let from = with_keep().view(View::new(some_view, every_user()));
    let to = with_keep().view(View::new(view_in_my_schema, every_user()).with(CASCADED));
    assert_eq!(
        migrate_with_renames(&from, &to, &to_my_schema()).await,
        [
            "ALTER VIEW \"some_view\" SET SCHEMA \"my_schema\";",
            "ALTER VIEW \"my_schema\".\"some_view\" SET (check_option = cascaded);",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:1981
#[tokio::test]
async fn move_view_to_a_new_schema_and_change_its_definition() {
    let from = with_users().view(View::new(some_view, one_for_each_user()));
    let to = with_users().view(View::new(view_in_my_schema, two_for_each_user()));
    assert_eq!(
        migrate_with_renames(&from, &to, &to_my_schema()).await,
        [
            "CREATE SCHEMA \"my_schema\";\n",
            "ALTER VIEW \"some_view\" SET SCHEMA \"my_schema\";",
            "DROP VIEW \"my_schema\".\"some_view\";",
            "CREATE VIEW \"my_schema\".\"some_view\" AS (SELECT 2 AS \"id\" FROM \"users\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:2006
#[tokio::test]
async fn a_view_that_moves_to_another_schema_with_a_new_name_and_a_new_definition_writes_sql_that_runs()
 {
    let with_keep = || with_users().table(keep);
    let from = with_keep().view(View::new(some_view, one_for_each_user()));
    let to = with_keep().view(View::new(new_view, two_for_each_user()));
    let (statements, rows) = migrate_rows_with_renames(
        &from,
        &to,
        &[Rename::view("public.some_view", "my_schema.new_view")],
        "INSERT INTO \"users\" DEFAULT VALUES",
        "SELECT \"id\" FROM \"my_schema\".\"new_view\"",
    )
    .await;
    assert_eq!(
        statements,
        [
            "ALTER VIEW \"some_view\" RENAME TO \"new_view\";",
            "ALTER VIEW \"new_view\" SET SCHEMA \"my_schema\";",
            "DROP VIEW \"my_schema\".\"new_view\";",
            "CREATE VIEW \"my_schema\".\"new_view\" AS (SELECT 2 AS \"id\" FROM \"users\");",
        ]
    );
    assert_eq!(rows, ["2"]);
}

// drizzle-kit/tests/postgres/pg-views.test.ts:2037
#[tokio::test]
async fn a_view_that_moves_to_another_schema_and_becomes_a_materialized_view_writes_sql_that_runs()
{
    let with_keep = || with_users().table(keep);
    let from = with_keep().view(View::new(some_view, one_for_each_user()));
    let to = with_keep().view(MaterializedView::new(
        view_in_my_schema,
        one_for_each_user(),
    ));
    assert_eq!(
        migrate_with_renames(&from, &to, &to_my_schema()).await,
        [
            "ALTER VIEW \"some_view\" SET SCHEMA \"my_schema\";",
            "DROP VIEW \"my_schema\".\"some_view\";",
            "CREATE MATERIALIZED VIEW \"my_schema\".\"some_view\" AS (SELECT 1 AS \"id\" FROM \"users\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-views.test.ts:2066
#[tokio::test]
async fn rename_view_and_change_its_definition() {
    let from = with_users().view(View::new(some_view, one_for_each_user()));
    let to = with_users().view(View::new(new_some_view, two_for_each_user()));
    assert_eq!(
        migrate_with_renames(&from, &to, &to_new_some_view()).await,
        [
            "ALTER VIEW \"some_view\" RENAME TO \"new_some_view\";",
            "DROP VIEW \"new_some_view\";",
            "CREATE VIEW \"new_some_view\" AS (SELECT 2 AS \"id\" FROM \"users\");",
        ]
    );
}
