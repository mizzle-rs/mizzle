//! The options of views where Drizzle has no test: their place in the snapshot, options that
//! change together with something else, and changes that need no statement.

#![expect(
    dead_code,
    reason = "nothing reads the rows of a view here, only its columns are used"
)]

mod common;
mod migration;
mod migrations_folder;

use common::entries;
use migration::{migrate, migrate_rows, migrate_with_renames, statements};
use migrations_folder::Folder;
use mizzle::prelude::*;
use mizzle::{
    CheckOption, MaterializedView, Schema, StorageParameters, VacuumIndexCleanup, View, ViewOptions,
};
use mizzle_kit::Rename;
use serde_json::json;

const NOTHING: [&str; 0] = [];

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    age: i32,
}

/// `users` after the migration: `age` has another type.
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
#[table(view, name = "adult_count")]
struct AdultCount {
    adults: i64,
}

const BARRIER: ViewOptions = ViewOptions {
    check_option: None,
    security_barrier: Some(true),
    security_invoker: None,
};

const INVOKER: ViewOptions = ViewOptions {
    check_option: None,
    security_barrier: None,
    security_invoker: Some(true),
};

fn adults_of_users() -> View {
    View::new(adults, sql!("select id from users where age > 17"))
}

fn stored_adults() -> MaterializedView {
    MaterializedView::new(adults, sql!("select id from users where age > 17"))
}

fn with_users(view: impl Into<mizzle::SchemaView>) -> Schema {
    Schema::new().table(users).view(view)
}

fn fillfactor(percent: i32) -> StorageParameters {
    StorageParameters {
        fillfactor: Some(percent),
        ..StorageParameters::default()
    }
}

// The fields are those of drizzle-kit/src/dialects/postgres/ddl.ts:155.
#[test]
fn the_snapshot_has_the_options() {
    let options = ViewOptions {
        check_option: Some(CheckOption::Local),
        ..BARRIER
    };
    let parameters = StorageParameters {
        autovacuum_vacuum_scale_factor: Some(0.05),
        vacuum_index_cleanup: Some(VacuumIndexCleanup::Auto),
        ..fillfactor(90)
    };
    let nothing_set = json!({
        "checkOption": null,
        "securityBarrier": null,
        "securityInvoker": null,
        "autovacuumEnabled": null,
        "autovacuumFreezeMaxAge": null,
        "autovacuumFreezeMinAge": null,
        "autovacuumFreezeTableAge": null,
        "autovacuumMultixactFreezeMaxAge": null,
        "autovacuumMultixactFreezeMinAge": null,
        "autovacuumMultixactFreezeTableAge": null,
        "autovacuumVacuumCostDelay": null,
        "autovacuumVacuumCostLimit": null,
        "autovacuumVacuumScaleFactor": null,
        "autovacuumVacuumThreshold": null,
        "fillfactor": null,
        "logAutovacuumMinDuration": null,
        "parallelWorkers": null,
        "toastTupleTarget": null,
        "userCatalogTable": null,
        "vacuumIndexCleanup": null,
        "vacuumTruncate": null,
    });

    let plain = &entries(&with_users(adults_of_users().with(options)), "views")[0];
    let mut with = nothing_set.clone();
    with["checkOption"] = json!("local");
    with["securityBarrier"] = json!(true);
    assert_eq!(plain["with"], with);
    assert_eq!(plain["withNoData"], json!(null));

    let stored = stored_adults()
        .with(parameters)
        .with_no_data()
        .using("heap")
        .tablespace("fast");
    let stored = &entries(&with_users(stored), "views")[0];
    let mut with = nothing_set;
    with["autovacuumVacuumScaleFactor"] = json!(0.05);
    with["fillfactor"] = json!(90);
    with["vacuumIndexCleanup"] = json!("auto");
    assert_eq!(stored["with"], with);
    assert_eq!(stored["withNoData"], json!(true));
    assert_eq!(stored["using"], json!("heap"));
    assert_eq!(stored["tablespace"], json!("fast"));

    let without = adults_of_users().with(ViewOptions::default());
    assert_eq!(
        entries(&with_users(without), "views")[0]["with"],
        json!(null)
    );
}

#[test]
fn generate_reads_the_options_back_and_check_sees_their_change() {
    let folder = Folder::new("generate_reads_the_options_back");
    let schema = |scale_factor| {
        with_users(stored_adults().with(StorageParameters {
            autovacuum_vacuum_scale_factor: Some(scale_factor),
            ..StorageParameters::default()
        }))
    };
    // All its digits are needed to read the same number back.
    let long = 1.0 / 11.0;
    folder.generate(&schema(long), "first");
    assert_eq!(folder.run(&schema(long), &["check"]).err(), None);

    let error = folder.run(&schema(0.3), &["check"]).err();
    let error = error.unwrap_or_default();
    assert!(error.contains("view `public.adults` is changed"), "{error}");
    let second = folder.generate(&schema(0.3), "second");
    let set = "ALTER MATERIALIZED VIEW \"adults\" SET (autovacuum_vacuum_scale_factor = 0.3);";
    assert!(folder.sql(&second).contains(set));
}

// `generate` has no statement for these changes, so `check` must not ask for a migration.
#[test]
fn a_change_without_a_statement_is_no_difference() {
    let folder = Folder::new("a_change_without_a_statement");
    folder.generate(&with_users(stored_adults().using("heap")), "first");
    for same in [
        stored_adults(),
        stored_adults().with_no_data(),
        stored_adults().using("heap").with_no_data(),
    ] {
        let schema = with_users(same);
        assert_eq!(folder.run(&schema, &["check"]).err(), None);
        assert!(folder.run(&schema, &["generate", "--name", "no"]).is_ok());
        assert_eq!(folder.migrations().len(), 1);
    }
}

// It would be a second change of the view, and the first statement would name a view that the
// migration drops.
#[tokio::test]
async fn a_view_that_is_created_again_gets_its_new_options_there() {
    let from = with_users(adults_of_users().with(BARRIER))
        .view(View::new(adult_count, select((count(),)).from(adults)).with(BARRIER));
    let to = Schema::new()
        .table(users_with_long_age)
        .view(adults_of_users().with(INVOKER))
        .view(View::new(adult_count, select((count(),)).from(adults)).with(BARRIER));
    assert_eq!(
        migrate(&from, &to).await,
        [
            "DROP VIEW \"adult_count\";",
            "DROP VIEW \"adults\";",
            "ALTER TABLE \"users\" ALTER COLUMN \"age\" SET DATA TYPE bigint USING \"age\"::bigint;",
            "CREATE VIEW \"adults\" WITH (security_invoker = true) AS (select id from users where age > 17);",
            "CREATE VIEW \"adult_count\" WITH (security_barrier = true) AS (select count(*) as \"adults\" from \"adults\");",
        ]
    );
}

#[tokio::test]
async fn a_view_that_another_one_reads_gets_new_options_in_place() {
    let counts = || View::new(adult_count, select((count(),)).from(adults));
    let from = with_users(adults_of_users().with(BARRIER)).view(counts());
    let to = with_users(adults_of_users().with(INVOKER)).view(counts());
    assert_eq!(
        migrate(&from, &to).await,
        [
            "ALTER VIEW \"adults\" SET (security_invoker = true);",
            "ALTER VIEW \"adults\" RESET (security_barrier);",
        ]
    );
}

#[tokio::test]
async fn every_option_of_a_materialized_view_can_change_at_once_and_its_rows_stay() {
    let from = with_users(stored_adults().with(fillfactor(90)));
    let to = with_users(
        stored_adults()
            .with(StorageParameters {
                parallel_workers: Some(2),
                ..StorageParameters::default()
            })
            .with_no_data()
            .tablespace("pg_default")
            .using("drizzle_heap"),
    );
    let insert = "insert into users values (1, 36), (2, 7); refresh materialized view adults";
    let (statements, rows) = migrate_rows(&from, &to, insert, "select id from adults").await;
    assert_eq!(
        statements,
        [
            "ALTER MATERIALIZED VIEW \"adults\" SET (parallel_workers = 2);",
            "ALTER MATERIALIZED VIEW \"adults\" RESET (fillfactor);",
            "ALTER MATERIALIZED VIEW \"adults\" SET TABLESPACE \"pg_default\";",
            "ALTER MATERIALIZED VIEW \"adults\" SET ACCESS METHOD \"drizzle_heap\";",
        ]
    );
    assert_eq!(rows, ["1"]);
}

#[tokio::test]
async fn a_view_in_a_renamed_schema_gets_new_options_under_its_new_name() {
    #[derive(Table)]
    #[table(view, schema = "old", name = "adults", ident = old_adults)]
    struct OldAdult {
        id: i32,
    }
    #[derive(Table)]
    #[table(view, schema = "new", name = "adults", ident = new_adults)]
    struct NewAdult {
        id: i32,
    }

    let from = Schema::new().view(View::new(old_adults, sql!("select 1 as id")));
    let to = Schema::new().view(View::new(new_adults, sql!("select 1 as id")).with(BARRIER));
    assert_eq!(
        migrate_with_renames(&from, &to, &[Rename::schema("old", "new")]).await,
        [
            "ALTER SCHEMA \"old\" RENAME TO \"new\";\n",
            "ALTER VIEW \"new\".\"adults\" SET (security_barrier = true);",
        ]
    );
}

// The test database has no such tablespace.
#[test]
fn the_name_of_a_tablespace_is_quoted() {
    let on_fast_disk = with_users(stored_adults().tablespace("Fast disk"));
    let create = statements(&Schema::new().table(users), &on_fast_disk);
    assert_eq!(
        create,
        [
            "CREATE MATERIALIZED VIEW \"adults\" TABLESPACE \"Fast disk\" AS (select id from users where age > 17);"
        ]
    );
    assert_eq!(
        statements(&with_users(stored_adults()), &on_fast_disk),
        ["ALTER MATERIALIZED VIEW \"adults\" SET TABLESPACE \"Fast disk\";"]
    );
}

#[tokio::test]
async fn the_last_call_of_with_counts() {
    let twice = with_users(adults_of_users().with(BARRIER).with(INVOKER));
    let once = with_users(adults_of_users().with(INVOKER));
    assert_eq!(migrate(&twice, &once).await, NOTHING);
}
