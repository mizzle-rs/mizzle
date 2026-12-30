//! `generate --merge` when one git branch renames a table and the other one has a view that
//! reads it. Drizzle has no test for this.

#![expect(
    dead_code,
    reason = "nothing reads the rows of a table here, only its columns are used"
)]

mod git_branches;
mod migration;
mod migrations_folder;

use git_branches::{assert_merged, assert_refused};
use mizzle::prelude::*;
use mizzle::{Schema, View};

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

/// `users` with its new name.
#[derive(Table)]
#[table(name = "people")]
struct Person {
    id: i32,
}

/// `users` in another Postgres schema.
#[derive(Table)]
#[table(schema = "crm", name = "users", ident = crm_users)]
struct CrmUser {
    id: i32,
}

/// `crm.users` after `crm` is renamed.
#[derive(Table)]
#[table(schema = "sales", name = "users", ident = sales_users)]
struct SalesUser {
    id: i32,
}

#[derive(Table)]
#[table(name = "tags")]
struct Tag {
    id: i32,
}

#[derive(Table)]
#[table(view, name = "first_ids")]
struct FirstId {
    id: i32,
}

const TO_PEOPLE: &[&str] = &["--rename", "table", "public.users", "people"];
const BACK_TO_USERS: &[&str] = &["--rename", "table", "public.people", "users"];

fn with_users() -> Schema {
    Schema::new().table(users).table(tags)
}

fn with_people() -> Schema {
    Schema::new().table(people).table(tags)
}

/// The text keeps the name `users` when the table in the code gets another one.
fn first_users() -> View {
    View::new(first_ids, sql!("select id from users where id < 10"))
}

fn first_tags() -> View {
    View::new(first_ids, sql!("select id from tags where id < 10"))
}

const CONFLICT: &str =
    "table `public.users`, which is removed or renamed, and view `public.first_ids`";

// The migration that creates the view fails where the rename ran before it.
#[test]
fn a_new_view_that_reads_a_renamed_table_is_refused() {
    let typed = View::new(first_ids, select((users.id,)).from(users));
    let to_crm: &[&str] = &["--rename", "table", "public.users", "crm.users"];
    let with_crm = Schema::new().table(crm_users).table(tags);
    let cases = [
        ("typed", typed, with_people(), TO_PEOPLE),
        ("sql", first_users(), with_people(), TO_PEOPLE),
        ("moved", first_users(), with_crm, to_crm),
    ];
    for (case, view, renamed, rename) in cases {
        assert_refused(
            &format!("a_new_view_that_reads_a_renamed_table_{case}"),
            &with_users(),
            [&[(with_users().view(view), &[])], &[(renamed, rename)]],
            &[CONFLICT],
        );
    }
}

#[test]
fn a_new_view_that_reads_a_table_of_a_renamed_schema_is_refused() {
    let base = || Schema::new().table(crm_users);
    let view = View::new(first_ids, select((crm_users.id,)).from(crm_users));
    let renamed = Schema::new().table(sales_users);
    assert_refused(
        "a_new_view_that_reads_a_table_of_a_renamed_schema",
        &base(),
        [
            &[(base().view(view), &[])],
            &[(renamed, &["--rename", "schema", "crm", "sales"])],
        ],
        &["table `crm.users`, which is removed or renamed, and view `public.first_ids`"],
    );
}

#[test]
fn a_view_that_begins_to_read_a_renamed_table_is_refused() {
    assert_refused(
        "a_view_that_begins_to_read_a_renamed_table",
        &with_users().view(first_tags()),
        [
            &[(with_users().view(first_users()), &[])],
            &[(with_people().view(first_tags()), TO_PEOPLE)],
        ],
        &[CONFLICT],
    );
}

// The migration of the view can run between the two renames, or the rename between the two
// migrations of the view.
#[test]
fn a_view_or_a_new_name_that_is_there_only_for_a_time_is_refused() {
    assert_refused(
        "a_new_view_and_a_table_that_is_renamed_and_back",
        &with_users(),
        [
            &[(with_users().view(first_users()), &[])],
            &[(with_people(), TO_PEOPLE), (with_users(), BACK_TO_USERS)],
        ],
        &[CONFLICT],
    );
    assert_refused(
        "a_view_for_a_time_that_reads_a_renamed_table",
        &with_users(),
        [
            &[(with_users().view(first_users()), &[]), (with_users(), &[])],
            &[(with_people(), TO_PEOPLE)],
        ],
        &[CONFLICT],
    );
}

#[tokio::test]
async fn a_new_view_that_reads_another_table_than_the_renamed_one_is_merged() {
    assert_merged(
        "a_new_view_that_reads_another_table_than_the_renamed_one",
        &with_users(),
        [
            &[(with_users().view(first_tags()), &[])],
            &[(with_people(), TO_PEOPLE)],
        ],
        &with_people().view(first_tags()),
    )
    .await;
}

// `DROP VIEW` works before and after the rename.
#[tokio::test]
async fn a_removed_view_that_reads_a_renamed_table_is_merged() {
    assert_merged(
        "a_removed_view_that_reads_a_renamed_table",
        &with_users().view(first_users()),
        [
            &[(with_users(), &[])],
            &[(with_people().view(first_users()), TO_PEOPLE)],
        ],
        &with_people(),
    )
    .await;
}
