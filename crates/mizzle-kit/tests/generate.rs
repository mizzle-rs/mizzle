//! The command `generate`, run on folders under `target/tmp`. The tests that name a
//! line of Drizzle check the same rule, on snapshots of format 8.

mod migrations_folder;

use std::fs;

use migrations_folder::Folder;
use mizzle::prelude::*;
use mizzle::{Schema, define};
use serde_json::json;

const ORIGIN: &str = "00000000-0000-0000-0000-000000000000";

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

#[test]
fn the_first_migration_creates_the_folder() {
    let folder = Folder::new("the_first_migration_creates_the_folder");

    let message = folder.run(&v1(), &["generate", "--name", "create_users"]);

    let name = folder.newest();
    assert_eq!(folder.migrations(), [name.as_str()]);
    let (time, suffix) = name.split_at(14);
    assert!(time.bytes().all(|byte| byte.is_ascii_digit()), "{name}");
    assert_eq!(suffix, "_create_users");
    assert_eq!(
        folder.sql(&name),
        "CREATE TABLE \"users\" (\n\t\"id\" integer NOT NULL\n);\n"
    );
    assert_eq!(folder.snapshot(&name)["prevIds"], json!([ORIGIN]));
    assert_eq!(
        message.unwrap(),
        format!(
            "Your SQL migration: {}",
            folder.display(&format!("{name}/migration.sql"))
        )
    );
}

// drizzle-kit/tests/postgres/folder-flow.test.ts:260
#[test]
fn the_next_migration_holds_only_what_is_new() {
    let folder = Folder::new("the_next_migration_holds_only_what_is_new");

    let first = folder.generate(&v1(), "create_users");
    let second = folder.generate(&v2(), "add_email");

    assert_eq!(
        folder.sql(&second),
        "ALTER TABLE \"users\" ADD COLUMN \"email\" text;--> statement-breakpoint\n\
         CREATE INDEX \"users_email_index\" ON \"users\" (\"email\");"
    );
    let first_id = &folder.snapshot(&first)["id"];
    let snapshot = folder.snapshot(&second);
    assert_ne!(snapshot["id"], *first_id);
    assert_eq!(snapshot["prevIds"], json!([first_id]));
}

#[test]
fn mod_rs_embeds_every_migration() {
    let folder = Folder::new("mod_rs_embeds_every_migration");
    let first = folder.generate(&v1(), "create_users");
    let second = folder.generate(&v2(), "add_email");

    assert_eq!(
        folder.read("mod.rs"),
        format!(
            "//! The migrations of this folder. `generate` writes this file, do not edit it.

use mizzle::Migration;

#[rustfmt::skip]
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(\"{first}\", include_str!(\"{first}/migration.sql\")),
    Migration::new(\"{second}\", include_str!(\"{second}/migration.sql\")),
];
"
        )
    );
}

// A merge of two git branches can leave a wrong `mod.rs`, or one with conflict markers.
#[test]
fn without_a_change_only_mod_rs_is_written() {
    let folder = Folder::new("without_a_change_only_mod_rs_is_written");
    folder.generate(&v2(), "create_users");
    let migrations = folder.migrations();
    let mod_rs = folder.read("mod.rs");
    fs::write(folder.path.join("mod.rs"), "<<<<<<< HEAD").unwrap();

    let message = folder.run(&v2(), &["generate", "--name", "nothing"]);

    assert_eq!(
        message.unwrap(),
        "No schema changes, nothing to migrate. `mod.rs` is up to date."
    );
    assert_eq!(folder.migrations(), migrations);
    assert_eq!(folder.read("mod.rs"), mod_rs);
}

// drizzle-kit/tests/postgres/folder-flow.test.ts:260
#[test]
fn a_custom_migration_is_empty_and_leaves_the_changes_for_the_next_one() {
    let folder = Folder::new("a_custom_migration_is_empty");
    let first = folder.generate(&v1(), "create_users");

    folder
        .run(&v2(), &["generate", "--custom", "--name", "backfill"])
        .unwrap();
    let custom = folder.newest();
    let third = folder.generate(&v2(), "add_email");

    assert_eq!(
        folder.sql(&custom),
        "-- Custom SQL migration file, put your code below! --\n"
    );
    let (first, custom) = (folder.snapshot(&first), folder.snapshot(&custom));
    assert_eq!(custom["ddl"], first["ddl"]);
    assert_eq!(custom["prevIds"], json!([first["id"]]));
    assert_eq!(folder.snapshot(&third)["prevIds"], json!([custom["id"]]));
    assert!(folder.sql(&third).starts_with("ALTER TABLE"));
}

#[test]
fn a_custom_migration_can_be_the_first() {
    let folder = Folder::new("a_custom_migration_can_be_the_first");

    folder
        .run(&v1(), &["generate", "--name=extensions", "--custom"])
        .unwrap();

    let snapshot = folder.snapshot(&folder.newest());
    assert_eq!(snapshot["ddl"], json!([]));
    assert_eq!(snapshot["prevIds"], json!([ORIGIN]));
}

// drizzle-kit/tests/postgres/folder-integrity.test.ts:193
#[test]
fn a_migration_sorts_after_the_one_before_when_the_clock_is_behind() {
    let folder = Folder::new("the_clock_is_behind");
    let first = folder.generate(&v1(), "create_users");
    folder.rename(&first, "29991231235959_create_users");

    assert_eq!(
        folder.generate(&v2(), "add_email"),
        "30000101000000_add_email"
    );
}

// drizzle-kit/tests/postgres/folder-integrity.test.ts:156
#[test]
fn the_newest_migration_can_be_deleted_and_generated_again() {
    let folder = Folder::new("the_newest_migration_can_be_deleted");
    let first = folder.generate(&v1(), "create_users");
    let wrong = folder.generate(&v2(), "wrong_name");
    folder.delete(&wrong);

    let second = folder.generate(&v2(), "add_email");

    assert_eq!(folder.migrations(), [first.as_str(), second.as_str()]);
    assert_eq!(
        folder.snapshot(&second)["prevIds"],
        json!([folder.snapshot(&first)["id"]])
    );
    assert!(!folder.read("mod.rs").contains("wrong_name"));
}

// drizzle-kit/tests/postgres/folder-integrity.test.ts:22
#[test]
fn a_missing_migration_is_an_error() {
    let folder = Folder::new("a_missing_migration_is_an_error");
    let first = folder.generate(&v1(), "create_users");
    let second = folder.generate(&v2(), "add_email");
    let missing = folder.snapshot(&first)["id"].as_str().unwrap().to_owned();
    folder.delete(&first);

    assert_eq!(
        folder.run(&v2(), &["generate", "--name", "next"]),
        Err(format!(
            "migration `{second}` follows the snapshot {missing}, which is not in the folder: \
             restore its migration from git, or delete `{second}` and every later migration, \
             and run `generate` again"
        ))
    );
}

// drizzle-kit/tests/postgres/folder-integrity.test.ts:99
#[test]
fn a_migration_that_sorts_before_its_parent_is_an_error() {
    let folder = Folder::new("a_migration_sorts_before_its_parent");
    let first = folder.generate(&v1(), "create_users");
    let second = folder.generate(&v2(), "add_email");
    folder.rename(&second, "20200101000000_add_email");

    assert_eq!(
        folder.run(&v2(), &["generate", "--name", "next"]),
        Err(format!(
            "migration `20200101000000_add_email` follows `{first}` but sorts before it, \
             so it would run first: rename its folder"
        ))
    );
}

#[test]
fn two_migrations_after_the_same_one_are_an_error() {
    let folder = Folder::new("two_migrations_after_the_same_one");
    folder.generate(&v1(), "create_users");
    let ours = folder.generate(&v2(), "ours");
    let theirs = folder.add_other_branch(&ours);

    for args in [
        &["generate", "--name", "next"][..],
        &["generate", "--name", "next", "--custom"],
    ] {
        assert_eq!(
            folder.run(&v2(), args),
            Err(format!(
                "the history has more than one end, `{ours}` and `{theirs}`: \
                 delete one that no shared database has run yet, and run `generate` again. \
                 If a shared database has run each of them, run `generate --merge --name <name>`"
            ))
        );
    }
}

// drizzle-kit/tests/postgres/folder-integrity.test.ts:123
#[test]
fn a_snapshot_that_cannot_be_read_is_an_error() {
    let folder = Folder::new("a_snapshot_that_cannot_be_read");
    let first = folder.generate(&v1(), "create_users");
    let snapshot = format!("{first}/snapshot.json");
    fs::write(folder.path.join(&snapshot), "<<<<<<< HEAD").unwrap();

    assert_eq!(
        folder.run(&v2(), &["generate", "--name", "next"]),
        Err(format!(
            "`{}` is not a snapshot of format 8: expected value at line 1 column 1",
            folder.display(&snapshot)
        ))
    );
}

#[test]
fn a_migration_without_one_of_its_files_is_an_error() {
    let folder = Folder::new("a_migration_without_one_of_its_files");
    for file in ["migration.sql", "snapshot.json"] {
        let migration = folder.generate(&v1(), "create_users");
        fs::remove_file(folder.path.join(&migration).join(file)).unwrap();

        assert_eq!(
            folder.run(&v1(), &["generate", "--name", "next"]),
            Err(format!(
                "migration `{migration}` has no `{file}`: restore the file from git, \
                 or delete the folder"
            ))
        );
        folder.delete(&migration);
    }
}

#[test]
fn a_migration_without_a_time_in_its_name_is_an_error() {
    let folder = Folder::new("a_migration_without_a_time_in_its_name");
    let first = folder.generate(&v1(), "create_users");
    folder.rename(&first, "0001_create_users");

    assert_eq!(
        folder.run(&v1(), &["generate", "--name", "next"]),
        Err("migration `0001_create_users` does not start with a time, \
             such as `20261224120000_create_orders`: rename its folder"
            .to_owned())
    );
}

#[test]
fn a_folder_that_is_not_a_migration_is_ignored() {
    let folder = Folder::new("a_folder_that_is_not_a_migration");
    fs::create_dir_all(folder.path.join("notes")).unwrap();
    fs::write(folder.path.join("README.md"), "How we migrate.").unwrap();

    folder
        .run(&v1(), &["generate", "--name", "create_users"])
        .unwrap();

    assert!(!folder.read("mod.rs").contains("notes"));
}

#[test]
fn a_refused_schema_writes_nothing() {
    #[derive(Table)]
    #[table(name = "logs")]
    struct Log {
        line: String,
    }
    let folder = Folder::new("a_refused_schema_writes_nothing");
    let first = folder.generate(&v1(), "create_users");

    let mistake = folder.run(
        &Schema::new().table(define(logs).primary_key_name("logs_pk")),
        &["generate", "--name", "next"],
    );
    assert!(
        mistake
            .unwrap_err()
            .starts_with("the schema cannot be migrated:")
    );
    assert_eq!(folder.migrations(), [first]);
}

#[test]
fn a_removed_index_needs_no_confirmation() {
    let folder = Folder::new("a_removed_index_needs_no_confirmation");
    folder.generate(&v2(), "create_users");

    let second = folder.generate(&Schema::new().table(users_with_email), "drop_index");

    assert_eq!(folder.sql(&second), "DROP INDEX \"users_email_index\";");
}

// Neither can lose a value: `set not null` fails when a row has none.
#[test]
fn another_default_or_not_null_needs_no_confirmation() {
    #[derive(Table)]
    #[table(name = "users", ident = users_with_default)]
    struct UserWithDefault {
        id: i32,
        #[column(default = "none")]
        email: String,
    }
    let folder = Folder::new("another_default_or_not_null_needs_no_confirmation");
    folder.generate(&Schema::new().table(users_with_email), "create_users");

    let second = folder.generate(&Schema::new().table(users_with_default), "require_email");

    assert_eq!(
        folder.sql(&second),
        "ALTER TABLE \"users\" ALTER COLUMN \"email\" SET DEFAULT 'none';--> statement-breakpoint\n\
         ALTER TABLE \"users\" ALTER COLUMN \"email\" SET NOT NULL;"
    );
}
