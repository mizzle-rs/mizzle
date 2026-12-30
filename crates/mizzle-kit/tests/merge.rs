//! `generate --merge`, on folders with the migrations of several git branches. Drizzle
//! merges in every `generate`. The tests that name a line of it check the same rule.

#![expect(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

mod git_branches;
mod migration;
mod migrations_folder;

use git_branches::{MERGE, assert_refused, two_branches};
use migrations_folder::Folder;
use mizzle::prelude::*;
use mizzle::{Schema, define};
use serde_json::{Value as Json, json};

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_note)]
struct UserWithNote {
    id: i32,
    note: Option<String>,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_number_as_note)]
struct UserWithNumberAsNote {
    id: i32,
    note: Option<i32>,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_flag_as_note)]
struct UserWithFlagAsNote {
    id: i32,
    note: Option<bool>,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_required_note)]
struct UserWithRequiredNote {
    id: i32,
    note: String,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_note_as_key)]
struct UserWithNoteAsKey {
    id: i32,
    #[column(primary_key)]
    note: String,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_priority)]
struct UserWithPriority {
    id: i32,
    priority: Option<i32>,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_both)]
struct UserWithBoth {
    id: i32,
    note: Option<String>,
    priority: Option<i32>,
}

#[derive(Table)]
#[table(name = "accounts")]
struct Account {
    id: i32,
    note: Option<String>,
}

#[derive(Table)]
#[table(name = "tags")]
struct Tag {
    #[column(primary_key)]
    id: i32,
}

#[derive(Table)]
#[table(name = "posts")]
struct Post {
    id: i32,
}

#[derive(Table)]
#[table(name = "likes")]
struct Like {
    id: i32,
}

#[derive(Table)]
#[table(name = "order", ident = order_table)]
struct Order {
    line_id: i32,
}

#[derive(Table)]
#[table(name = "order_line")]
struct OrderLine {
    id: i32,
}

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "role")]
enum Role {
    Admin,
    Guest,
}

#[derive(Table)]
#[table(name = "roles")]
struct UserRole {
    role: Role,
}

#[derive(Table)]
#[table(name = "guests")]
struct Guest {
    role: Role,
}

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "role")]
enum OnlyAdmin {
    Admin,
}

#[derive(Table)]
#[table(name = "roles", ident = roles_with_one_label)]
struct UserRoleWithOneLabel {
    role: OnlyAdmin,
}

#[derive(Table)]
#[table(name = "roles", ident = roles_with_text)]
struct UserRoleWithText {
    role: String,
}

fn schema() -> Schema {
    Schema::new()
}

fn generate(folder: &Folder, schema: &Schema, name: &str, args: &[&str]) -> String {
    let args = [&["generate", "--name", name], args].concat();
    folder.run(schema, &args).unwrap();
    folder.newest()
}

/// Generates a migration on a git branch of its own, so the next one follows the same
/// migration as this one.
fn generate_on_branch(folder: &Folder, schema: &Schema, name: &str, args: &[&str]) -> String {
    let migration = generate(folder, schema, name, args);
    folder.move_to_other_branch(&migration);
    migration
}

/// Runs `generate --merge`, and checks that no change is left after it. Gives the name
/// of the merge.
fn merge(folder: &Folder, schema: &Schema) -> String {
    folder.run(schema, &MERGE).unwrap();
    let merge = folder.newest();
    assert!(merge.ends_with("_merge"), "{merge}");
    folder.run(schema, &["check"]).unwrap();
    merge
}

/// The error of `generate --merge`, which must write nothing.
fn refused_merge(folder: &Folder, schema: &Schema) -> String {
    let migrations = folder.migrations();
    let mod_rs = folder.read("mod.rs");
    let error = folder.run(schema, &MERGE).unwrap_err();
    assert_eq!(folder.migrations(), migrations);
    assert_eq!(folder.read("mod.rs"), mod_rs);
    error
}

fn conflict(conflicts: &str) -> String {
    format!(
        "the branches cannot be merged, so nothing was written. These changes do not go \
         together:\n{conflicts}\n\n\
         Delete the migrations of one branch, and run `generate` again. First undo their \
         changes by hand in each database that ran them"
    )
}

fn other_changes(differences: &str) -> String {
    format!(
        "the schema in the code is not what the branches make together, so nothing was written. \
         A merge has no SQL: take every other change out of the code, and run `generate` for it \
         after the merge:\n{differences}"
    )
}

/// The ids of `migrations`, as `prevIds` has them.
fn ids(folder: &Folder, migrations: &[&str]) -> Json {
    let ids = migrations
        .iter()
        .map(|it| folder.snapshot(it)["id"].clone());
    ids.collect()
}

/// The entries that the snapshot of a single migration to `schema` has.
fn ddl(schema: &Schema) -> Json {
    let json = migration::snapshot(schema).to_json().unwrap();
    serde_json::from_str::<Json>(&json).unwrap()["ddl"].clone()
}

/// Runs the migrations on Postgres twice, with the two branches in both orders: staging
/// can have run one branch first, and production the other.
async fn run_in_both_orders(folder: &Folder, [first, ours, theirs, merge]: [&str; 4]) {
    for order in [[first, ours, theirs, merge], [first, theirs, ours, merge]] {
        migration::run(&order.map(|name| folder.sql(name))).await;
    }
}

#[tokio::test]
async fn a_merge_joins_two_branches_and_has_no_sql() {
    let folder = Folder::new("a_merge_joins_two_branches");
    let first = folder.generate(&schema().table(users), "create_users");
    let ours = schema().table(define(users_with_note).index(users_with_note.note));
    let ours = generate_on_branch(&folder, &ours, "add_note", &[]);
    let theirs = schema().table(users_with_priority).table(tags);
    let theirs = generate(&folder, &theirs, "add_priority", &[]);
    folder.bring_other_branches_back();
    let both = schema()
        .table(define(users_with_both).index(users_with_both.note))
        .table(tags);

    let merge = merge(&folder, &both);

    let snapshot = folder.snapshot(&merge);
    assert_eq!(snapshot["prevIds"], ids(&folder, &[&theirs, &ours]));
    assert_eq!(snapshot["ddl"], ddl(&both));
    assert_eq!(snapshot["renames"], json!([]));
    assert_eq!(
        folder.sql(&merge),
        "-- Joins the migrations of several git branches. There is no SQL to run. --\n"
    );
    assert!(folder.read("mod.rs").contains(&merge));
    run_in_both_orders(&folder, [&first, &ours, &theirs, &merge]).await;
}

#[test]
fn the_next_migration_follows_the_merge() {
    let folder = Folder::new("the_next_migration_follows_the_merge");
    folder.generate(&schema().table(users), "create_users");
    generate_on_branch(&folder, &schema().table(users).table(tags), "tags", &[]);
    generate(&folder, &schema().table(users).table(posts), "posts", &[]);
    folder.bring_other_branches_back();
    let both = schema().table(users).table(tags).table(posts);
    let merge = merge(&folder, &both);

    let next = folder.generate(&both.table(likes), "likes");

    assert_eq!(folder.snapshot(&next)["prevIds"], ids(&folder, &[&merge]));
    assert_eq!(
        folder.sql(&next),
        "CREATE TABLE \"likes\" (\n\t\"id\" integer NOT NULL\n);\n"
    );
}

// drizzle-kit/tests/postgres/merge-flow.test.ts:18
// Two of the branches share a migration that the first one does not have.
#[test]
fn a_merge_joins_three_branches() {
    let folder = Folder::new("a_merge_joins_three_branches");
    folder.generate(&schema().table(users), "create_users");
    let a = generate_on_branch(&folder, &schema().table(users_with_note), "a", &[]);
    let shared = || schema().table(users).table(tags);
    generate(&folder, &shared(), "shared", &[]);
    let b = generate_on_branch(&folder, &shared().table(posts), "b", &[]);
    let c = generate(&folder, &shared().table(likes), "c", &[]);
    folder.bring_other_branches_back();

    let all = schema()
        .table(users_with_note)
        .table(tags)
        .table(posts)
        .table(likes);
    let merge = merge(&folder, &all);

    let snapshot = folder.snapshot(&merge);
    let mut ends = [a, b, c];
    ends.sort_by(|one, other| other.cmp(one));
    let ends: Vec<&str> = ends.iter().map(String::as_str).collect();
    assert_eq!(snapshot["prevIds"], ids(&folder, &ends));
    assert_eq!(snapshot["ddl"], ddl(&all));
}

// drizzle-kit/tests/postgres/merge-flow.test.ts:42
#[test]
fn a_branch_can_have_several_migrations() {
    let folder = Folder::new("a_branch_can_have_several_migrations");
    folder.generate(&schema().table(users), "create_users");
    let ours = generate(&folder, &schema().table(users).table(tags), "tags", &[]);
    let next = schema().table(users_with_note).table(tags);
    generate_on_branch(&folder, &next, "note", &[]);
    folder.move_to_other_branch(&ours);
    generate(&folder, &schema().table(users_with_priority), "theirs", &[]);
    folder.bring_other_branches_back();

    merge(&folder, &schema().table(users_with_both).table(tags));
}

// drizzle-kit/tests/postgres/merge-flow.test.ts:143
#[test]
fn a_branch_that_comes_after_a_merge_is_merged_again() {
    let folder = Folder::new("a_branch_that_comes_after_a_merge");
    folder.generate(&schema().table(users), "create_users");
    generate_on_branch(&folder, &schema().table(users).table(tags), "ours", &[]);
    generate(&folder, &schema().table(users).table(posts), "theirs", &[]);
    folder.bring_other_branches_back();
    let joined = schema().table(users).table(tags).table(posts);
    merge(&folder, &joined);

    // The late branch has only the first migration.
    for migration in &folder.migrations()[1..] {
        folder.move_to_other_branch(migration);
    }
    generate(&folder, &schema().table(users_with_note), "late", &[]);
    folder.bring_other_branches_back();

    let all = schema().table(users_with_note).table(tags).table(posts);
    merge(&folder, &all);
}

// Two people repair the main branch at the same time, and both go on from there. What
// they share is then not one last migration, but two.
#[test]
fn two_merges_of_the_same_branches_are_merged() {
    let folder = Folder::new("two_merges_of_the_same_branches");
    folder.generate(&schema().table(users), "create_users");
    generate_on_branch(&folder, &schema().table(users).table(tags), "tags", &[]);
    generate(&folder, &schema().table(users).table(posts), "posts", &[]);
    folder.bring_other_branches_back();
    let joined = || schema().table(tags).table(posts);

    let our_merge = merge(&folder, &joined().table(users));
    generate_on_branch(&folder, &joined().table(users_with_note), "note", &[]);
    folder.move_to_other_branch(&our_merge);
    let args = ["generate", "--merge", "--name", "their_merge"];
    folder.run(&joined().table(users), &args).unwrap();
    let theirs = joined().table(users_with_priority);
    generate(&folder, &theirs, "priority", &[]);
    folder.bring_other_branches_back();

    merge(&folder, &joined().table(users_with_both));
}

#[test]
fn two_branches_that_both_started_the_folder_are_merged() {
    let folder = Folder::new("two_branches_that_both_started");
    generate_on_branch(&folder, &schema().table(tags), "tags", &[]);
    generate(&folder, &schema().table(posts), "posts", &[]);
    folder.bring_other_branches_back();

    merge(&folder, &schema().table(tags).table(posts));
}

#[tokio::test]
async fn one_branch_can_remove_what_the_other_does_not_use() {
    let folder = Folder::new("one_branch_can_remove");
    let first = schema().table(users_with_note).table(tags);
    let first = folder.generate(&first, "create");
    let ours = schema().table(users).table(tags);
    let confirm = ["--confirm-data-loss", "column", "public.users.note"];
    let ours = generate_on_branch(&folder, &ours, "drop_note", &confirm);
    let theirs = schema().table(users_with_both);
    let confirm = ["--confirm-data-loss", "table", "public.tags"];
    let theirs = generate(&folder, &theirs, "drop_tags", &confirm);
    folder.bring_other_branches_back();

    let merge = merge(&folder, &schema().table(users_with_priority));

    run_in_both_orders(&folder, [&first, &ours, &theirs, &merge]).await;
}

// Each branch removes a column of the enum, and the other one still has a column of it. So no
// migration drops the enum, and no schema in the code has it.
#[tokio::test]
async fn an_enum_without_a_column_is_dropped_after_the_merge() {
    let base = schema().table(roles).table(guests);
    let confirm: &[&str] = &["--confirm-data-loss", "table", "public.guests"];
    let ours = schema().table(roles_with_text).table(guests);
    let (folder, mut names) = two_branches(
        "an_enum_without_a_column",
        &base,
        [&[(ours, &[])], &[(schema().table(roles), confirm)]],
    );
    let both = schema().table(roles_with_text);

    folder.run(&both, &MERGE).unwrap();

    let error = folder.run(&both, &["check"]).unwrap_err();
    assert!(error.contains("- enum `public.role` is removed"), "{error}");
    let next = folder.generate(&both, "drop_role");
    assert_eq!(folder.sql(&next), "DROP TYPE \"role\";");
    folder.run(&both, &["check"]).unwrap();
    names.push(next);
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    run_in_both_orders(&folder, names.try_into().unwrap()).await;
}

// Postgres keeps `users_note_key` for a table that is now `accounts`.
#[test]
fn a_renamed_table_keeps_the_names_of_its_constraints() {
    let folder = Folder::new("a_merge_keeps_the_names_of_constraints");
    let base = || schema().table(define(users_with_note).unique(users_with_note.note));
    let renamed = || schema().table(define(accounts).unique(accounts.note));
    folder.generate(&base(), "create_users");
    let rename = ["--rename", "table", "public.users", "accounts"];
    generate_on_branch(&folder, &renamed(), "rename", &rename);
    generate(&folder, &base().table(tags), "tags", &[]);
    folder.bring_other_branches_back();

    let merge = merge(&folder, &renamed().table(tags));

    let ddl = folder.snapshot(&merge)["ddl"].to_string();
    assert!(ddl.contains("users_note_key"), "{ddl}");
    assert!(!ddl.contains("accounts_note_key"), "{ddl}");
}

// Also when both made the same change: the second `add column` would fail.
#[test]
fn the_same_change_in_both_branches_is_refused() {
    let confirm = ["--confirm-data-loss", "column", "public.users.note"];
    let without = || schema().table(users);
    let with_note = || schema().table(users_with_note);
    let with_number = || schema().table(users_with_number_as_note);
    let cases: [(&str, Schema, Schema, &[&str]); 3] = [
        ("add", without(), with_note(), &[]),
        ("remove", with_note(), without(), &confirm),
        ("change", with_note(), with_number(), &confirm),
    ];
    for (case, base, changed, args) in cases {
        let folder = Folder::new(&format!("the_same_change_in_both_branches_{case}"));
        folder.generate(&base, "create_users");
        generate_on_branch(&folder, &changed, "ours", args);
        generate(&folder, &changed, "theirs", args);
        folder.bring_other_branches_back();

        assert_eq!(
            refused_merge(&folder, &changed),
            conflict("- column `public.users.note`, which both branches changed"),
            "{case}"
        );
    }
}

#[test]
fn two_different_changes_of_one_column_are_refused() {
    let folder = Folder::new("two_different_changes_of_one_column");
    folder.generate(&schema().table(users_with_note), "create_users");
    let confirm = ["--confirm-data-loss", "column", "public.users.note"];
    let removed = schema().table(users);
    generate_on_branch(&folder, &removed, "remove", &confirm);
    let changed = schema().table(users_with_number_as_note);
    generate(&folder, &changed, "change", &confirm);
    folder.bring_other_branches_back();

    for code in [removed, changed] {
        assert_eq!(
            refused_merge(&folder, &code),
            conflict("- column `public.users.note`, which both branches changed")
        );
    }
}

// Each case ends where it began. A migration of the other branch can run before that, so the
// end alone does not say that both fit.
#[test]
fn what_a_branch_changes_and_changes_back_is_refused() {
    let with_text = || schema().table(users_with_note);
    let with_number = || schema().table(users_with_number_as_note);
    let with_flag = || schema().table(users_with_flag_as_note);
    let new_table = || schema().table(users_with_note).table(tags);
    let confirm_note: &[&str] = &["--confirm-data-loss", "column", "public.users.note"];
    let confirm_tags: &[&str] = &["--confirm-data-loss", "table", "public.tags"];

    assert_refused(
        "a_type_and_back",
        &with_number(),
        [
            &[(with_text(), &[]), (with_number(), confirm_note)],
            &[(with_flag(), confirm_note)],
        ],
        &["column `public.users.note`, which both branches changed"],
    );
    assert_refused(
        "a_new_table_and_back",
        &with_text(),
        [
            &[(new_table(), &[]), (with_text(), confirm_tags)],
            &[(new_table(), &[])],
        ],
        &["table `public.tags`, which both branches changed"],
    );
}

// The primary key made the column `not null`, so no migration of the branch lists it as changed.
#[test]
fn a_column_that_stays_not_null_after_a_primary_key_is_refused() {
    let confirm_note: &[&str] = &["--confirm-data-loss", "column", "public.users.note"];
    assert_refused(
        "a_column_that_was_in_a_primary_key",
        &schema().table(users_with_note),
        [
            &[
                (schema().table(users_with_note_as_key), &[]),
                (schema().table(users_with_required_note), &[]),
            ],
            &[(schema().table(users_with_number_as_note), confirm_note)],
        ],
        &["column `public.users.note`, which both branches changed"],
    );
}

// Postgres does not drop an enum while a column has it.
#[test]
fn an_enum_that_a_branch_replaces_and_a_column_that_has_it_for_a_time_are_refused() {
    let both_labels = || schema().table(roles);
    let one_label = || schema().table(roles_with_one_label);
    let more_columns = || schema().table(roles).table(guests);
    let confirm_guests: &[&str] = &["--confirm-data-loss", "table", "public.guests"];
    let conflict = "enum `public.role`, which has a removed, moved or renamed label, and column \
                    `public.guests.role`";

    assert_refused(
        "an_enum_that_is_replaced_twice",
        &both_labels(),
        [
            &[(one_label(), &[]), (both_labels(), &[])],
            &[(more_columns(), &[])],
        ],
        &[conflict],
    );
    assert_refused(
        "a_column_that_has_a_replaced_enum_for_a_time",
        &both_labels(),
        [
            &[(more_columns(), &[]), (both_labels(), confirm_guests)],
            &[(one_label(), &[])],
        ],
        &[conflict],
    );
}

// The migration that drops the table drops the changes too, and nothing creates them again.
#[test]
fn a_change_in_a_table_that_the_other_branch_removes_and_adds_back_is_refused() {
    let base = || schema().table(users).table(tags);
    let without = || schema().table(tags);
    let confirm: &[&str] = &["--confirm-data-loss", "table", "public.users"];
    let new_column = schema().table(users_with_note).table(tags);
    let new_index = schema().table(define(users).index(users.id)).table(tags);
    let cases = [
        ("column", new_column, "column `public.users.note`"),
        ("index", new_index, "index `public.users.users_id_index`"),
    ];
    for (case, changed, conflict) in cases {
        assert_refused(
            &format!("a_change_in_a_table_that_is_removed_and_added_back_{case}"),
            &base(),
            [&[(changed, &[])], &[(without(), confirm), (base(), &[])]],
            &[&format!(
                "table `public.users`, which is removed or renamed, and {conflict}"
            )],
        );
    }
}

// Postgres does not drop an enum while a column has it.
#[test]
fn a_new_column_of_an_enum_that_the_other_branch_removes_and_adds_back_is_refused() {
    let base = || schema().table(roles);
    assert_refused(
        "a_new_column_of_an_enum_that_is_removed_and_added_back",
        &base(),
        [
            &[(base().table(guests), &[])],
            &[(schema().table(roles_with_text), &[]), (base(), &[])],
        ],
        &["enum `public.role`, which is removed or renamed, and column `public.guests.role`"],
    );
}

#[test]
fn a_table_that_one_of_two_first_migrations_creates_for_a_time_is_refused() {
    let folder = Folder::new("a_table_of_a_first_migration_for_a_time");
    let both = || schema().table(users).table(tags);
    let ours = generate(&folder, &both(), "ours", &[]);
    let confirm = ["--confirm-data-loss", "table", "public.tags"];
    generate_on_branch(&folder, &schema().table(users), "drop_tags", &confirm);
    folder.move_to_other_branch(&ours);
    generate(&folder, &schema().table(tags), "theirs", &[]);
    folder.bring_other_branches_back();

    assert_eq!(
        refused_merge(&folder, &both()),
        conflict("- table `public.tags`, which both branches changed")
    );
}

#[test]
fn a_table_that_both_branches_create_is_one_line() {
    let folder = Folder::new("a_table_that_both_branches_create");
    folder.generate(&schema().table(users), "create_users");
    let both = schema().table(users).table(tags);
    generate_on_branch(&folder, &both, "ours", &[]);
    generate(&folder, &both, "theirs", &[]);
    folder.bring_other_branches_back();

    assert_eq!(
        refused_merge(&folder, &both),
        conflict("- table `public.tags`, which both branches changed")
    );
}

// Postgres would create the second one as `order_line_id_key1` (#138).
#[test]
fn one_name_for_two_constraints_is_refused() {
    let folder = Folder::new("one_name_for_two_constraints");
    folder.generate(&schema().table(users), "create_users");
    let ours = || {
        schema()
            .table(users)
            .table(define(order_table).unique(order_table.line_id))
    };
    generate_on_branch(&folder, &ours(), "ours", &[]);
    let theirs = schema()
        .table(users)
        .table(define(order_line).unique(order_line.id));
    generate(&folder, &theirs, "theirs", &[]);
    folder.bring_other_branches_back();
    let both = ours().table(define(order_line).unique(order_line.id));

    assert_eq!(
        refused_merge(&folder, &both),
        conflict(
            "- unique constraint `public.order.order_line_id_key` and \
             unique constraint `public.order_line.order_line_id_key`, which have the same name"
        )
    );
}

#[test]
fn a_change_that_no_branch_has_is_refused() {
    let folder = Folder::new("a_change_that_no_branch_has");
    folder.generate(&schema().table(users), "create_users");
    generate_on_branch(&folder, &schema().table(users).table(tags), "ours", &[]);
    generate(&folder, &schema().table(users).table(posts), "theirs", &[]);
    folder.bring_other_branches_back();

    let other = schema().table(users_with_note).table(tags);
    assert_eq!(
        refused_merge(&folder, &other),
        other_changes("- column `public.users.note` is new\n- table `public.posts` is removed")
    );
}

// The migration of the new column fails when it runs after the other one.
#[test]
fn a_new_column_in_a_table_that_the_other_branch_removes_or_renames_is_refused() {
    let remove = ["--confirm-data-loss", "table", "public.users"];
    let rename = ["--rename", "table", "public.users", "accounts"];
    let cases: [(&str, Schema, &[&str]); 2] = [
        ("remove", schema().table(tags), &remove),
        ("rename", schema().table(accounts).table(tags), &rename),
    ];
    for (case, ours, args) in cases {
        let folder = Folder::new(&format!("a_new_column_in_a_gone_table_{case}"));
        folder.generate(&schema().table(users_with_note).table(tags), "create");
        generate_on_branch(&folder, &ours, "ours", args);
        let theirs = schema().table(users_with_both).table(tags);
        generate(&folder, &theirs, "theirs", &[]);
        folder.bring_other_branches_back();

        assert_eq!(
            refused_merge(&folder, &ours),
            conflict(
                "- table `public.users`, which is removed or renamed, and column `public.users.priority`"
            ),
            "{case}"
        );
    }
}

#[test]
fn a_folder_without_branches_has_nothing_to_merge() {
    let folder = Folder::new("nothing_to_merge");
    let nothing = "there is nothing to merge, because no two migrations follow the same one: \
                   run `generate` without `--merge`";
    let schema = schema().table(users);

    assert_eq!(folder.run(&schema, &MERGE), Err(nothing.to_owned()));
    assert!(!folder.path.exists());

    folder.generate(&schema, "create_users");
    assert_eq!(refused_merge(&folder, &schema), nothing);
}
