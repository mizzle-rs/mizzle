//! `generate --rename`, run on folders under `target/tmp`: the question that `generate`
//! asks without it, and the renames that it refuses.

mod migrations_folder;

use migrations_folder::Folder;
use mizzle::prelude::*;
use mizzle::{Schema, define};
use mizzle_kit::check;
use serde_json::json;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    email: String,
}

#[derive(Table)]
#[table(name = "accounts")]
struct Account {
    id: i32,
    email: String,
}

#[derive(Table)]
#[table(name = "accounts", ident = accounts_with_mail)]
struct AccountWithMail {
    id: i32,
    mail: String,
}

#[derive(Table)]
#[table(name = "people")]
struct Person {
    id: i32,
}

#[derive(Table)]
#[table(schema = "crm", name = "users", ident = crm_users)]
struct CrmUser {
    id: i32,
    email: String,
}

#[derive(Table)]
#[table(schema = "sales", name = "users", ident = sales_users)]
struct SalesUser {
    id: i32,
    email: String,
}

#[derive(Table)]
#[table(schema = "crm", name = "notes", ident = crm_notes)]
struct CrmNote {
    id: i32,
}

#[derive(Table)]
#[table(schema = "sales", name = "notes", ident = sales_notes)]
struct SalesNote {
    id: i32,
}

fn users_with_index() -> Schema {
    Schema::new().table(define(users).index(users.email))
}

fn accounts_with_index() -> Schema {
    Schema::new().table(define(accounts_with_mail).index(accounts_with_mail.mail))
}

#[test]
fn a_rename_is_written_to_the_migration_and_the_snapshot() {
    let folder = Folder::new("a_rename_is_written");
    folder.generate(&users_with_index(), "create_users");

    folder
        .generate_next(
            &accounts_with_index(),
            &[
                "--rename",
                "column",
                "public.accounts.email",
                "mail",
                "--rename",
                "table",
                "public.users",
                "accounts",
            ],
        )
        .unwrap();

    let second = folder.newest();
    assert_eq!(
        folder.sql(&second),
        "ALTER TABLE \"users\" RENAME TO \"accounts\";--> statement-breakpoint\n\
         ALTER TABLE \"accounts\" RENAME COLUMN \"email\" TO \"mail\";"
    );
    let snapshot = folder.snapshot(&second);
    assert_eq!(
        snapshot["renames"],
        json!([
            "public.users->public.accounts",
            "public.accounts.email->public.accounts.mail"
        ])
    );
    let entries = snapshot["ddl"].as_array().unwrap();
    let index = entries.iter().find(|it| it["entityType"] == "indexes");
    assert_eq!(index.unwrap()["name"], "users_email_index");

    // The kept name of the index is no difference.
    check(&accounts_with_index(), &folder.path).unwrap();
    assert!(
        folder
            .generate_next(&accounts_with_index(), &[])
            .unwrap()
            .starts_with("No schema changes")
    );
}

#[test]
fn without_an_answer_the_possible_renames_are_printed() {
    let folder = Folder::new("without_an_answer");
    let first = folder.generate(&Schema::new().table(users), "create_users");

    assert_eq!(
        folder.generate_next(
            &Schema::new().table(accounts).table(people).table(crm_users),
            &[]
        ),
        Err(
            "this migration can lose data, so nothing was written. Add one line for each change \
             to the command:\n\n\
             table `public.users` is gone:\n  \
             if renamed: --rename table public.users accounts\n  \
             if renamed: --rename table public.users people\n  \
             if renamed: --rename table public.users crm.users\n  \
             if deleted: --confirm-data-loss table public.users"
                .to_owned()
        )
    );
    assert_eq!(folder.migrations(), [first]);
}

#[test]
fn after_a_rename_of_the_table_its_columns_are_asked_for() {
    let folder = Folder::new("after_a_rename_of_the_table");
    folder.generate(&Schema::new().table(users), "create_users");

    let error = folder
        .generate_next(
            &Schema::new().table(accounts_with_mail),
            &["--rename", "table", "public.users", "accounts"],
        )
        .unwrap_err();

    assert!(
        error.contains(
            "column `public.accounts.email` is gone:\n  \
             if renamed: --rename column public.accounts.email mail\n"
        ),
        "{error}"
    );
}

// Its tables would be asked for one by one otherwise, each with every new table.
#[test]
fn a_new_name_of_a_schema_is_one_question() {
    let folder = Folder::new("a_new_name_of_a_schema");
    let from = Schema::new().table(crm_users).table(crm_notes);
    let to = Schema::new().table(sales_users).table(sales_notes);
    folder.generate(&from, "create_crm");

    let error = folder.generate_next(&to, &[]).unwrap_err();
    assert!(
        error.contains(
            "\n\nschema `crm` is gone:\n  \
             if renamed: --rename schema crm sales\n"
        ),
        "{error}"
    );
    assert!(!error.contains("table `crm.users`"), "{error}");

    folder
        .generate_next(&to, &["--rename", "schema", "crm", "sales"])
        .unwrap();
    assert_eq!(
        folder.sql(&folder.newest()),
        "ALTER SCHEMA \"crm\" RENAME TO \"sales\";\n"
    );
}

#[test]
fn the_tables_of_a_schema_can_move_one_by_one() {
    let folder = Folder::new("the_tables_of_a_schema_can_move");
    let from = Schema::new().table(crm_users).table(crm_notes);
    let to = Schema::new().table(sales_users).table(sales_notes);
    folder.generate(&from, "create_crm");
    let users_move = ["--rename", "table", "crm.users", "sales.users"];

    let error = folder.generate_next(&to, &users_move).unwrap_err();
    assert!(
        error.contains(
            "table `crm.notes` is gone:\n  if renamed: --rename table crm.notes sales.notes\n"
        ),
        "{error}"
    );
    assert!(!error.contains("--rename schema"), "{error}");

    let notes_move = ["--rename", "table", "crm.notes", "sales.notes"];
    folder
        .generate_next(&to, &[users_move, notes_move].concat())
        .unwrap();
    assert_eq!(
        folder.sql(&folder.newest()),
        "CREATE SCHEMA \"sales\";\n--> statement-breakpoint\n\
         ALTER TABLE \"crm\".\"users\" SET SCHEMA \"sales\";\n--> statement-breakpoint\n\
         ALTER TABLE \"crm\".\"notes\" SET SCHEMA \"sales\";\n--> statement-breakpoint\n\
         DROP SCHEMA \"crm\";\n"
    );
}

#[test]
fn a_rename_that_does_not_fit_is_an_error() {
    let folder = Folder::new("a_rename_that_does_not_fit");
    let from = Schema::new().table(users).table(people);
    let first = folder.generate(&from, "create_users");

    let to = Schema::new().table(accounts).table(people);
    let cases = [
        (
            ["schema", "public", "crm"],
            "cannot rename schema `public`: the last migration has no such schema. `public` \
             cannot be renamed, but its tables can move to another schema",
        ),
        (
            ["table", "users", "accounts"],
            "cannot rename table `users`: the last migration has no such table. Write \
             `schema.table`, with the new name of a renamed schema",
        ),
        (
            ["column", "public.users.mail", "email"],
            "cannot rename column `public.users.mail`: the last migration has no such column. \
             Write `schema.table.column`, with the new names of a renamed schema and a \
             renamed table",
        ),
        (
            ["table", "public.people", "accounts"],
            "cannot rename table `public.people`: the schema in the code still has it",
        ),
        (
            ["table", "public.users", "clients"],
            "cannot rename table `public.users` to `clients`: the schema in the code has no \
             new table of this name",
        ),
        (
            ["table", "public.users", "people"],
            "cannot rename table `public.users` to `people`: the schema in the code has no \
             new table of this name",
        ),
    ];
    for (rename, message) in cases {
        let args = [&["--rename"], &rename[..]].concat();
        assert_eq!(
            folder.generate_next(&to, &args),
            Err(message.to_owned()),
            "{rename:?}"
        );
    }
    assert_eq!(folder.migrations(), [first]);
}

// A column cannot move to another table.
#[test]
fn a_column_is_renamed_within_its_table() {
    #[derive(Table)]
    #[table(name = "users", ident = users_without_email)]
    struct UserWithoutEmail {
        id: i32,
    }
    #[derive(Table)]
    #[table(name = "people", ident = people_with_email)]
    struct PersonWithEmail {
        id: i32,
        email: String,
    }
    let folder = Folder::new("a_column_is_renamed_within_its_table");
    let from = Schema::new().table(users).table(people);
    folder.generate(&from, "create_users");

    let to = Schema::new()
        .table(users_without_email)
        .table(people_with_email);
    for new_name in ["email", "public.people.email"] {
        let args = ["--rename", "column", "public.users.email", new_name];
        let error = folder.generate_next(&to, &args).unwrap_err();
        assert!(error.contains("no new column of this name"), "{error}");
    }
    // It is no question either.
    let error = folder.generate_next(&to, &[]).unwrap_err();
    assert!(
        error.contains("column `public.users.email` is gone:"),
        "{error}"
    );
    assert!(!error.contains("--rename"), "{error}");
}
