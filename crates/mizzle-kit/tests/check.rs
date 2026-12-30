//! `check`, on folders that `generate` wrote. The tests that name a line of Drizzle
//! check the same rule: Drizzle warns about a changed schema, and here it is an error.

mod migrations_folder;

use std::fs;

use migrations_folder::Folder;
use mizzle::prelude::*;
use mizzle::{Schema, define};
use mizzle_kit::{CheckError, check};

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_email)]
struct UserWithEmail {
    id: i32,
    email: Option<String>,
}

fn v1() -> Schema {
    Schema::new().table(users)
}

fn v2() -> Schema {
    Schema::new().table(define(users_with_email).index(users_with_email.email))
}

const PASSED: &str = "The migrations match the schema.";

// drizzle-kit/tests/postgres/check-schema.test.ts:17
#[test]
fn a_folder_that_matches_the_schema_passes() {
    let folder = Folder::new("check_a_folder_that_matches");
    folder.generate(&v1(), "create_users");
    folder.generate(&v2(), "add_email");

    assert_eq!(folder.run(&v2(), &["check"]), Ok(PASSED.to_owned()));
    check(&v2(), &folder.path).unwrap();
}

// drizzle-kit/tests/postgres/check-schema.test.ts:24
#[test]
fn a_change_without_a_migration_is_an_error_and_writes_nothing() {
    let folder = Folder::new("check_a_change_without_a_migration");
    let first = folder.generate(&v1(), "create_users");
    let mod_rs = folder.read("mod.rs");

    assert_eq!(
        folder.run(&v2(), &["check"]),
        Err(
            "the schema differs from the migrations, run `generate` to write the next one:\n\
             - column `public.users.email` is new\n\
             - index `public.users.users_email_index` is new"
                .to_owned()
        )
    );
    assert_eq!(folder.migrations(), [first]);
    assert_eq!(folder.read("mod.rs"), mod_rs);
}

#[test]
fn every_kind_of_difference_is_listed() {
    #[derive(Table)]
    #[table(name = "users", ident = users_with_big_id)]
    struct UserWithBigId {
        id: i64,
    }
    #[derive(Table)]
    #[table(schema = "shop", name = "orders")]
    struct Order {
        #[column(primary_key)]
        id: i64,
        cents: i64,
    }
    let folder = Folder::new("check_every_kind_of_difference");
    folder.generate(&v2(), "create_users");

    let schema = Schema::new()
        .table(users_with_big_id)
        .table(define(orders).index(orders.cents));

    // The columns and the index of the new table have no line of their own.
    assert_eq!(
        folder.run(&schema, &["check"]),
        Err(
            "the schema differs from the migrations, run `generate` to write the next one:\n\
             - schema `shop` is new\n\
             - table `shop.orders` is new\n\
             - column `public.users.id` is changed\n\
             - column `public.users.email` is removed\n\
             - index `public.users.users_email_index` is removed"
                .to_owned()
        )
    );
}

// drizzle-kit/tests/postgres/check-schema.test.ts:89
#[test]
fn a_schema_without_any_migration_is_an_error() {
    let folder = Folder::new("check_a_schema_without_any_migration");

    assert_eq!(
        folder.run(&v1(), &["check"]),
        Err(
            "the schema differs from the migrations, run `generate` to write the next one:\n\
             - table `public.users` is new"
                .to_owned()
        )
    );
    assert!(!folder.path.exists());
}

// `generate` writes no SQL for it either.
#[test]
fn a_default_name_that_is_written_out_passes() {
    let folder = Folder::new("check_a_default_name_that_is_written_out");
    folder.generate(&v2(), "create_users");

    let index = mizzle::Index::on(users_with_email.email).name("users_email_index");
    let schema = Schema::new().table(define(users_with_email).index(index));

    assert_eq!(folder.run(&schema, &["check"]), Ok(PASSED.to_owned()));
}

// A custom migration does not look at the schema, so it hides no change of it.
#[test]
fn a_change_after_a_custom_migration_is_an_error() {
    let folder = Folder::new("check_a_change_after_a_custom_migration");
    folder.generate(&v1(), "create_users");
    folder
        .run(&v2(), &["generate", "--custom", "--name", "backfill"])
        .unwrap();

    assert!(matches!(
        check(&v2(), &folder.path),
        Err(CheckError::SchemaChanged { .. })
    ));
    check(&v1(), &folder.path).unwrap();
}

// Two branches that made the same change leave no difference to the schema.
#[test]
fn two_migrations_after_the_same_one_are_an_error() {
    let folder = Folder::new("check_two_migrations_after_the_same_one");
    folder.generate(&v1(), "create_users");
    let ours = folder.generate(&v2(), "ours");
    let theirs = folder.add_other_branch(&ours);

    assert_eq!(
        folder.run(&v2(), &["check"]),
        Err(format!(
            "the history has more than one end, `{ours}` and `{theirs}`: \
             delete one that no shared database has run yet, and run `generate` again. \
             If a shared database has run each of them, run `generate --merge --name <name>`"
        ))
    );
}

// drizzle-kit/tests/postgres/folder-integrity.test.ts:22
#[test]
fn a_missing_migration_is_an_error() {
    let folder = Folder::new("check_a_missing_migration");
    let first = folder.generate(&v1(), "create_users");
    folder.generate(&v2(), "add_email");
    folder.delete(&first);

    let error = folder.run(&v2(), &["check"]).unwrap_err();
    assert!(error.contains("which is not in the folder"), "{error}");
}

#[test]
fn a_mod_rs_that_generate_would_write_differently_is_an_error() {
    let folder = Folder::new("check_a_wrong_mod_rs");
    folder.generate(&v1(), "create_users");
    let old_mod_rs = folder.read("mod.rs");
    folder.generate(&v2(), "add_email");
    let path = folder.path.join("mod.rs");
    let message = format!(
        "`{}` is not the list of the migrations in the folder: run `generate`, \
         which writes the file again",
        folder.display("mod.rs")
    );

    for wrong in [&old_mod_rs, "<<<<<<< HEAD"] {
        fs::write(&path, wrong).unwrap();
        assert_eq!(folder.run(&v2(), &["check"]), Err(message.clone()));
        assert_eq!(folder.read("mod.rs"), wrong);
    }
    fs::remove_file(&path).unwrap();
    assert_eq!(folder.run(&v2(), &["check"]), Err(message));

    folder
        .run(&v2(), &["generate", "--name", "nothing"])
        .unwrap();
    check(&v2(), &folder.path).unwrap();
}

// Git can write the file so on Windows.
#[test]
fn a_mod_rs_with_windows_line_ends_passes() {
    let folder = Folder::new("check_windows_line_ends");
    folder.generate(&v1(), "create_users");
    let mod_rs = folder.read("mod.rs").replace('\n', "\r\n");
    fs::write(folder.path.join("mod.rs"), mod_rs).unwrap();

    check(&v1(), &folder.path).unwrap();
}

// drizzle-kit/tests/postgres/check-schema.test.ts:100
#[test]
fn a_schema_with_a_mistake_is_an_error() {
    let folder = Folder::new("check_a_schema_with_a_mistake");
    folder.generate(&v1(), "create_users");

    assert_eq!(
        folder.run(&v1().table(users), &["check"]),
        Err("the schema cannot be migrated:\n- table `public.users` is listed twice".to_owned())
    );
}

#[test]
fn a_copied_migration_is_an_error() {
    let folder = Folder::new("check_a_copied_migration");
    let first = folder.generate(&v1(), "create_users");
    folder.generate(&v2(), "add_email");
    let copy = "29990101000000_copy";
    fs::create_dir(folder.path.join(copy)).unwrap();
    fs::write(folder.path.join(copy).join("migration.sql"), "select 1;").unwrap();
    folder.write_snapshot(copy, &folder.snapshot(&first));

    let error = folder.run(&v2(), &["check"]).unwrap_err();
    let expected = format!("migration `{copy}` has the id of `{first}` in its `snapshot.json`");
    assert!(error.starts_with(&expected), "{error}");
}

#[test]
fn a_huge_number_of_dimensions_does_not_panic() {
    let folder = Folder::new("check_a_huge_number_of_dimensions");
    let first = folder.generate(&v1(), "create_users");
    let mut snapshot = folder.snapshot(&first);
    let entities = snapshot["ddl"].as_array_mut().unwrap();
    let is_column = |entity: &&mut serde_json::Value| entity["entityType"] == "columns";
    entities.iter_mut().find(is_column).unwrap()["dimensions"] = u64::MAX.into();
    folder.write_snapshot(&first, &snapshot);

    folder.generate_next(&v1(), &[]).unwrap_err();
}
