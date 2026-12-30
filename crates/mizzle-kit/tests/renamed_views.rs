//! `--rename view` where Drizzle has no test: what the view keeps, what else changes in the
//! same migration, and a rename that does not fit. Drizzle's cases are in
//! `pg_views_renamed.rs`.

#![expect(
    dead_code,
    reason = "nothing reads the rows of a view here, only its columns are used"
)]

mod git_branches;
mod migration;
mod migrations_folder;

use git_branches::{assert_merged, assert_refused};
use migration::{migrate_rows_with_renames, migrate_with_renames};
use migrations_folder::Folder;
use mizzle::prelude::*;
use mizzle::{MaterializedView, Schema, Sequence, View, ViewOptions};
use mizzle_kit::{Rename, check};
use serde_json::json;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    age: i32,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_long_age)]
struct UserWithLongAge {
    id: i32,
    age: i64,
}

#[derive(Table)]
#[table(view, name = "adults")]
struct Adult {
    id: i32,
}

#[derive(Table)]
#[table(view, name = "grown_ups")]
struct GrownUp {
    id: i32,
}

#[derive(Table)]
#[table(view, schema = "crm", name = "adults", ident = crm_adults)]
struct CrmAdult {
    id: i32,
}

#[derive(Table)]
#[table(view, schema = "crm", name = "grown_ups", ident = crm_grown_ups)]
struct CrmGrownUp {
    id: i32,
}

#[derive(Table)]
#[table(view, schema = "sales", name = "adults", ident = sales_adults)]
struct SalesAdult {
    id: i32,
}

#[derive(Table)]
#[table(view, schema = "sales", name = "grown_ups", ident = sales_grown_ups)]
struct SalesGrownUp {
    id: i32,
}

/// It reads `adults` or `grown_ups`.
#[derive(Table)]
#[table(view, name = "first_adults")]
struct FirstAdult {
    id: i32,
}

const RENAME: [&str; 4] = ["--rename", "view", "public.adults", "grown_ups"];

fn to_grown_ups() -> [Rename; 1] {
    [Rename::view("public.adults", "grown_ups")]
}

fn with_users() -> Schema {
    Schema::new().table(users)
}

fn from_18() -> Expr<(), mizzle::type_rules::SqlQuery> {
    sql!("select id from users where age > 17")
}

fn from_21() -> Expr<(), mizzle::type_rules::SqlQuery> {
    sql!("select id from users where age > 20")
}

#[test]
fn a_rename_is_written_to_the_migration_and_the_snapshot() {
    let folder = Folder::new("a_renamed_view_is_written");
    let to = with_users().view(View::new(grown_ups, from_18()));
    folder.generate(
        &with_users().view(View::new(adults, from_18())),
        "create_adults",
    );

    let args = [&["generate", "--name", "rename_adults"], &RENAME[..]].concat();
    folder.run(&to, &args).unwrap();

    let second = folder.newest();
    assert_eq!(
        folder.sql(&second),
        "ALTER VIEW \"adults\" RENAME TO \"grown_ups\";"
    );
    assert_eq!(
        folder.snapshot(&second)["renames"],
        json!(["public.adults->public.grown_ups"])
    );
    check(&to, &folder.path).unwrap();
}

// A view has no data of its own, so `generate` does not ask.
#[test]
fn without_the_argument_the_view_is_created_again() {
    let folder = Folder::new("without_the_argument_the_view");
    folder.generate(
        &with_users().view(View::new(adults, from_18())),
        "create_adults",
    );
    let second = folder.generate(
        &with_users().view(View::new(grown_ups, from_18())),
        "rename_adults",
    );
    assert_eq!(
        folder.sql(&second),
        "DROP VIEW \"adults\";--> statement-breakpoint\n\
         CREATE VIEW \"grown_ups\" AS (select id from users where age > 17);"
    );
}

#[tokio::test]
async fn a_materialized_view_keeps_its_rows_and_its_indexes() {
    let from = with_users().view(MaterializedView::new(adults, from_18()));
    let to = with_users().view(MaterializedView::new(grown_ups, from_18()));
    let insert = "insert into users values (1, 30); \
                  refresh materialized view adults; \
                  create index adults_by_id on adults (id); \
                  delete from users";
    let query = "select id::text from grown_ups \
                 union all select indexname from pg_indexes where tablename = 'grown_ups'";
    let (_, rows) = migrate_rows_with_renames(&from, &to, &to_grown_ups(), insert, query).await;
    assert_eq!(rows, ["1", "adults_by_id"]);
}

#[tokio::test]
async fn a_view_that_reads_a_renamed_view_is_created_again() {
    let from = with_users()
        .view(View::new(adults, from_18()))
        .view(View::new(first_adults, select(()).from(adults)));
    let to = with_users()
        .view(View::new(grown_ups, from_18()))
        .view(View::new(first_adults, select(()).from(grown_ups)));
    assert_eq!(
        migrate_with_renames(&from, &to, &to_grown_ups()).await,
        [
            "ALTER VIEW \"adults\" RENAME TO \"grown_ups\";",
            "DROP VIEW \"first_adults\";",
            "CREATE VIEW \"first_adults\" AS (select \"id\" from \"grown_ups\");",
        ]
    );
}

// The query of `first_adults` still has the old name when the views are dropped. The schema
// lists it first, so only this name says that it has to go before `grown_ups`.
#[tokio::test]
async fn a_view_that_reads_a_renamed_view_is_dropped_before_it() {
    let from = with_users()
        .view(View::new(first_adults, select(()).from(adults)))
        .view(View::new(adults, from_18()));
    let to = with_users()
        .view(View::new(first_adults, select(()).from(grown_ups)))
        .view(View::new(grown_ups, from_21()));
    assert_eq!(
        migrate_with_renames(&from, &to, &to_grown_ups()).await,
        [
            "ALTER VIEW \"adults\" RENAME TO \"grown_ups\";",
            "DROP VIEW \"first_adults\";",
            "DROP VIEW \"grown_ups\";",
            "CREATE VIEW \"grown_ups\" AS (select id from users where age > 20);",
            "CREATE VIEW \"first_adults\" AS (select \"id\" from \"grown_ups\");",
        ]
    );
}

// `adults` is also a column in the query of the view itself, which does not make it wait for
// itself.
#[tokio::test]
async fn a_renamed_view_whose_query_has_its_old_name_is_dropped_after_its_readers() {
    let from = with_users()
        .view(View::new(first_adults, select(()).from(adults)))
        .view(View::new(
            adults,
            sql!("select id from (select id, age as adults from users) as ages where adults > 17"),
        ));
    let to = with_users()
        .view(View::new(first_adults, select(()).from(grown_ups)))
        .view(View::new(grown_ups, from_21()));
    let statements = migrate_with_renames(&from, &to, &to_grown_ups()).await;
    assert_eq!(
        statements[1..3],
        ["DROP VIEW \"first_adults\";", "DROP VIEW \"grown_ups\";"]
    );
}

#[tokio::test]
async fn a_renamed_view_is_created_again_when_its_column_gets_another_type() {
    let from = with_users().view(View::new(adults, from_18()));
    let to = Schema::new()
        .table(users_with_long_age)
        .view(View::new(grown_ups, from_18()));
    assert_eq!(
        migrate_with_renames(&from, &to, &to_grown_ups()).await,
        [
            "ALTER VIEW \"adults\" RENAME TO \"grown_ups\";",
            "DROP VIEW \"grown_ups\";",
            "ALTER TABLE \"users\" ALTER COLUMN \"age\" SET DATA TYPE bigint USING \"age\"::bigint;",
            "CREATE VIEW \"grown_ups\" AS (select id from users where age > 17);",
        ]
    );
}

// `crm.adults` has the old name in another schema, and `crm.grown_ups` the new one.
#[tokio::test]
async fn a_view_of_the_same_name_in_another_schema_is_not_renamed() {
    let first_of_crm = || View::new(first_adults, sql!("select id from crm.grown_ups"));
    let crm_view = || View::new(crm_adults, sql!("select 1 as id"));
    let from = Schema::new()
        .view(first_of_crm())
        .view(View::new(adults, sql!("select 1 as id")))
        .view(crm_view())
        .view(View::new(crm_grown_ups, sql!("select 1 as id")));
    let to = Schema::new()
        .view(first_of_crm())
        .view(View::new(grown_ups, sql!("select 1 as id")))
        .view(crm_view())
        .view(View::new(crm_grown_ups, sql!("select 2 as id")));
    assert_eq!(
        migrate_with_renames(&from, &to, &to_grown_ups()).await,
        [
            "ALTER VIEW \"adults\" RENAME TO \"grown_ups\";",
            "DROP VIEW \"first_adults\";",
            "DROP VIEW \"crm\".\"grown_ups\";",
            "CREATE VIEW \"crm\".\"grown_ups\" AS (select 2 as id);",
            "CREATE VIEW \"first_adults\" AS (select id from crm.grown_ups);",
        ]
    );
}

#[tokio::test]
async fn something_new_can_take_the_old_name() {
    #[derive(Table)]
    #[table(name = "adults", ident = adults_table)]
    struct AdultRow {
        id: i32,
    }
    let from = with_users().view(View::new(adults, from_18()));
    let to = with_users().view(View::new(grown_ups, from_18()));

    let with_table = to.clone().table(adults_table);
    assert_eq!(
        migrate_with_renames(&from, &with_table, &to_grown_ups()).await,
        [
            "ALTER VIEW \"adults\" RENAME TO \"grown_ups\";",
            "CREATE TABLE \"adults\" (\n\t\"id\" integer NOT NULL\n);\n",
        ]
    );

    let with_sequence = to.sequence(Sequence::new("adults"));
    let statements = migrate_with_renames(&from, &with_sequence, &to_grown_ups()).await;
    assert_eq!(
        statements[0],
        "ALTER VIEW \"adults\" RENAME TO \"grown_ups\";"
    );
    assert!(statements[1].starts_with("CREATE SEQUENCE"));
}

#[tokio::test]
async fn a_view_can_leave_a_schema_that_is_dropped() {
    let from = Schema::new().view(View::new(crm_adults, sql!("select 1 as id")));
    let to = Schema::new().view(View::new(adults, sql!("select 1 as id")));
    assert_eq!(
        migrate_with_renames(&from, &to, &[Rename::view("crm.adults", "public.adults")]).await,
        [
            "ALTER VIEW \"crm\".\"adults\" SET SCHEMA \"public\";",
            "DROP SCHEMA \"crm\";\n",
        ]
    );
}

#[tokio::test]
async fn a_view_and_its_schema_can_be_renamed_together() {
    let from = Schema::new().view(View::new(crm_adults, sql!("select 1 as id")));
    let to = Schema::new().view(View::new(sales_grown_ups, sql!("select 1 as id")));
    let renames = [
        Rename::view("sales.adults", "grown_ups"),
        Rename::schema("crm", "sales"),
    ];
    assert_eq!(
        migrate_with_renames(&from, &to, &renames).await,
        [
            "ALTER SCHEMA \"crm\" RENAME TO \"sales\";\n",
            "ALTER VIEW \"sales\".\"adults\" RENAME TO \"grown_ups\";",
        ]
    );
}

#[test]
fn a_rename_that_does_not_fit_is_an_error() {
    let folder = Folder::new("a_rename_of_a_view_that_does_not_fit");
    let from = with_users()
        .view(View::new(adults, from_18()))
        .view(View::new(crm_adults, from_18()));
    let first = folder.generate(&from, "create_adults");
    let to = with_users()
        .view(View::new(grown_ups, from_18()))
        .view(View::new(crm_adults, from_18()))
        .view(View::new(sales_adults, from_18()));

    let cases = [
        (
            ["adults", "grown_ups"],
            "cannot rename view `adults`: the last migration has no such view. Write \
             `schema.view`, with the new name of a renamed schema",
        ),
        (
            ["public.users", "grown_ups"],
            "cannot rename view `public.users`: the last migration has no such view. Write \
             `schema.view`, with the new name of a renamed schema",
        ),
        (
            ["crm.adults", "public.grown_ups"],
            "cannot rename view `crm.adults`: the schema in the code still has it",
        ),
        // Another schema has to stand in front of the new name.
        (
            ["public.adults", "adults"],
            "cannot rename view `public.adults` to `adults`: the schema in the code has no new \
             view of this name",
        ),
        (
            ["public.adults", "crm.adults"],
            "cannot rename view `public.adults` to `crm.adults`: the schema in the code has no \
             new view of this name",
        ),
    ];
    for ([old, new], message) in cases {
        let args = ["generate", "--name", "next", "--rename", "view", old, new];
        assert_eq!(folder.run(&to, &args), Err(message.to_owned()));
    }
    assert_eq!(folder.migrations(), [first]);
}

#[test]
fn a_view_that_one_branch_renames_and_the_other_one_changes_is_refused() {
    let invoker = ViewOptions {
        security_invoker: Some(true),
        ..ViewOptions::default()
    };
    let base = with_users().view(View::new(adults, from_18()));
    let renamed = with_users().view(View::new(grown_ups, from_18()));
    let with_option = with_users().view(View::new(adults, from_18()).with(invoker));
    assert_refused(
        "a_view_that_one_branch_renames_and_the_other_one_changes",
        &base,
        [&[(renamed, &RENAME)], &[(with_option, &[])]],
        &["view `public.adults`, which both branches changed"],
    );
}

// The migration that creates the new view fails where the other one ran before it.
#[test]
fn a_new_view_that_reads_a_renamed_view_of_the_other_branch_is_refused() {
    let base = with_users().view(View::new(adults, from_18()));
    let renamed = with_users().view(View::new(grown_ups, from_18()));
    let query = sql!("select id from adults where id < 10");
    let with_new_view = base.clone().view(View::new(first_adults, query));
    assert_refused(
        "a_new_view_that_reads_a_renamed_view",
        &base,
        [&[(renamed, &RENAME)], &[(with_new_view, &[])]],
        &["view `public.adults`, which is removed or renamed, and view `public.first_adults`"],
    );
}

// `DROP VIEW` works before and after the rename.
#[tokio::test]
async fn a_removed_view_that_reads_a_renamed_view_of_the_other_branch_is_merged() {
    let reads_adults = || View::new(first_adults, sql!("select id from adults where id < 10"));
    let base = with_users().view(View::new(adults, from_18()));
    let renamed = with_users().view(View::new(grown_ups, from_18()));
    assert_merged(
        "a_removed_view_that_reads_a_renamed_view",
        &base.clone().view(reads_adults()),
        [
            &[(renamed.clone().view(reads_adults()), &RENAME)],
            &[(base, &[])],
        ],
        &renamed,
    )
    .await;
}
