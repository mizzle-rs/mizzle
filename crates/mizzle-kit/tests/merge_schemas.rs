//! `generate --merge` when one git branch removes or renames a Postgres schema and the other one
//! puts something into it. Drizzle has no test for this.

#![expect(
    dead_code,
    reason = "nothing reads the rows of a table here, only its columns are used"
)]

mod git_branches;
mod migration;
mod migrations_folder;

use git_branches::{MERGE, assert_merged, assert_refused, two_branches};
use mizzle::prelude::*;
use mizzle::{Schema, Sequence, View};

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

#[derive(Table)]
#[table(schema = "crm", name = "customers")]
struct Customer {
    id: i32,
}

#[derive(Table)]
#[table(schema = "crm", name = "customers", ident = customers_with_note)]
struct CustomerWithNote {
    id: i32,
    note: Option<String>,
}

/// `customers` after `crm` is renamed.
#[derive(Table)]
#[table(schema = "sales", name = "customers", ident = sales_customers)]
struct SalesCustomer {
    id: i32,
}

#[derive(Table)]
#[table(schema = "crm", name = "leads")]
struct Lead {
    id: i32,
}

#[derive(Table)]
#[table(schema = "crm", name = "notes")]
struct Note {
    id: i32,
}

#[derive(Table)]
#[table(name = "tags")]
struct Tag {
    id: i32,
}

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(schema = "crm", name = "status")]
enum Status {
    Open,
}

/// It is in `public`, and only its enum is in `crm`.
#[derive(Table)]
#[table(name = "tasks")]
struct Task {
    status: Status,
}

#[derive(Table)]
#[table(view, schema = "crm", name = "first_users")]
struct FirstUser {
    id: i32,
}

const CONFIRM_CRM: &[&str] = &["--confirm-data-loss", "schema", "crm"];
const CONFIRM_LEADS: &[&str] = &["--confirm-data-loss", "table", "crm.leads"];

fn without_crm() -> Schema {
    Schema::new().table(users)
}

fn with_crm() -> Schema {
    without_crm().table(customers)
}

fn removed_and(new: &str) -> String {
    format!("schema `crm`, which is removed or renamed, and {new}")
}

// `DROP SCHEMA` fails where the new thing exists already.
#[test]
fn something_new_in_a_schema_that_the_other_branch_removes_and_adds_back_is_refused() {
    let first_users_view = View::new(first_users, sql!("select id from users where id < 10"));
    let lead_numbers = Sequence::new("lead_numbers").schema("crm");
    let cases = [
        ("table", with_crm().table(leads), "table `crm.leads`"),
        ("enum", with_crm().table(tasks), "enum `crm.status`"),
        (
            "sequence",
            with_crm().sequence(lead_numbers),
            "sequence `crm.lead_numbers`",
        ),
        (
            "view",
            with_crm().view(first_users_view),
            "view `crm.first_users`",
        ),
    ];
    for (case, changed, new) in cases {
        assert_refused(
            &format!("a_schema_that_is_removed_and_added_back_{case}"),
            &with_crm(),
            [
                &[(changed, &[])],
                &[(without_crm(), CONFIRM_CRM), (with_crm(), &[])],
            ],
            &[&removed_and(new)],
        );
    }
}

// The migration of the new table fails where the schema is gone already.
#[test]
fn a_new_table_in_a_schema_that_the_other_branch_removes_or_renames_is_refused() {
    let renamed = without_crm().table(sales_customers);
    let rename: &[&str] = &["--rename", "schema", "crm", "sales"];
    let cases = [
        ("removed", without_crm(), CONFIRM_CRM),
        ("renamed", renamed, rename),
    ];
    for (case, changed, args) in cases {
        assert_refused(
            &format!("a_new_table_in_a_schema_that_is_{case}"),
            &with_crm(),
            [&[(with_crm().table(leads), &[])], &[(changed, args)]],
            &[&removed_and("table `crm.leads`")],
        );
    }
}

// The schema can be dropped while the table is there.
#[test]
fn a_table_that_is_in_a_removed_schema_only_for_a_time_is_refused() {
    assert_refused(
        "a_table_in_a_removed_schema_for_a_time",
        &with_crm(),
        [
            &[(with_crm().table(leads), &[]), (with_crm(), CONFIRM_LEADS)],
            &[(without_crm(), CONFIRM_CRM), (with_crm(), &[])],
        ],
        &[&removed_and("table `crm.leads`")],
    );
}

// The table says enough: a line for the schema would name the same change again.
#[test]
fn a_new_column_in_a_removed_schema_is_one_line() {
    assert_refused(
        "a_new_column_in_a_removed_schema",
        &with_crm(),
        [
            &[(without_crm().table(customers_with_note), &[])],
            &[(without_crm(), CONFIRM_CRM), (with_crm(), &[])],
        ],
        &["table `crm.customers`, which is removed or renamed, and column `crm.customers.note`"],
    );
}

#[tokio::test]
async fn a_new_table_in_a_schema_that_loses_another_table_is_merged() {
    let base = with_crm().table(leads);
    assert_merged(
        "a_new_table_in_a_schema_that_loses_another_table",
        &base,
        [
            &[(with_crm().table(leads).table(notes), &[])],
            &[(with_crm(), CONFIRM_LEADS)],
        ],
        &with_crm().table(notes),
    )
    .await;
}

// No migration drops the schema, because each branch still has a table in it.
#[test]
fn a_schema_that_both_branches_leave_empty_is_dropped_after_the_merge() {
    let confirm_customers: &[&str] = &["--confirm-data-loss", "table", "crm.customers"];
    let (folder, _) = two_branches(
        "a_schema_that_both_branches_leave_empty",
        &with_crm().table(leads),
        [
            &[(with_crm(), CONFIRM_LEADS)],
            &[(without_crm().table(leads), confirm_customers)],
        ],
    );

    folder.run(&without_crm(), &MERGE).unwrap();

    let next = folder.generate(&without_crm(), "drop_crm");
    assert_eq!(folder.sql(&next), "DROP SCHEMA \"crm\";\n");
}

#[tokio::test]
async fn a_new_table_in_another_schema_than_the_removed_one_is_merged() {
    assert_merged(
        "a_new_table_in_another_schema_than_the_removed_one",
        &with_crm(),
        [
            &[(with_crm().table(tags), &[])],
            &[(without_crm(), CONFIRM_CRM)],
        ],
        &without_crm().table(tags),
    )
    .await;
}
