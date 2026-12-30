//! `generate --merge` when one git branch puts a column into a primary key and the other one
//! makes the column nullable. Drizzle has no test for this.

#![expect(
    dead_code,
    reason = "nothing reads the rows of a table here, only its columns are used"
)]

mod git_branches;
mod migration;
mod migrations_folder;

use git_branches::{assert_merged, assert_refused};
use mizzle::Schema;
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    note: String,
    city: String,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_optional_note)]
struct UserWithOptionalNote {
    id: i32,
    note: Option<String>,
    city: String,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_optional_city)]
struct UserWithOptionalCity {
    id: i32,
    note: String,
    city: Option<String>,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_note_as_key)]
struct UserWithNoteAsKey {
    id: i32,
    #[column(primary_key)]
    note: String,
    city: String,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_note_as_key_and_optional_city)]
struct UserWithNoteAsKeyAndOptionalCity {
    id: i32,
    #[column(primary_key)]
    note: String,
    city: Option<String>,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_id_as_key)]
struct UserWithIdAsKey {
    #[column(primary_key)]
    id: i32,
    note: String,
    city: String,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_id_as_key_and_optional_note)]
struct UserWithIdAsKeyAndOptionalNote {
    #[column(primary_key)]
    id: i32,
    note: Option<String>,
    city: String,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_id_and_note_as_key)]
struct UserWithIdAndNoteAsKey {
    #[column(primary_key)]
    id: i32,
    #[column(primary_key)]
    note: String,
    city: String,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_long_id)]
struct UserWithLongId {
    id: i64,
    note: String,
    city: String,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_long_id_as_key)]
struct UserWithLongIdAsKey {
    #[column(primary_key)]
    id: i64,
    note: String,
    city: String,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_optional_id)]
struct UserWithOptionalId {
    id: Option<i32>,
    note: String,
    city: String,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_optional_long_id)]
struct UserWithOptionalLongId {
    id: Option<i64>,
    note: String,
    city: String,
}

#[derive(Table)]
#[table(name = "tags")]
struct Tag {
    note: String,
}

#[derive(Table)]
#[table(name = "tags", ident = tags_with_key)]
struct TagWithKey {
    #[column(primary_key)]
    note: String,
}

const CONFLICT: &str = "column `public.users.note`, which becomes nullable, and primary key \
                        `public.users.users_pkey`";

fn required() -> Schema {
    Schema::new().table(users)
}

fn optional() -> Schema {
    Schema::new().table(users_with_optional_note)
}

fn with_key() -> Schema {
    Schema::new().table(users_with_note_as_key)
}

// Postgres refuses `DROP NOT NULL` where the key exists already.
#[test]
fn a_nullable_column_that_the_other_branch_puts_into_a_new_primary_key_is_refused() {
    assert_refused(
        "a_nullable_column_in_a_new_primary_key",
        &required(),
        [&[(with_key(), &[])], &[(optional(), &[])]],
        &[CONFLICT],
    );
}

#[test]
fn a_nullable_column_that_the_other_branch_adds_to_a_primary_key_is_refused() {
    let base = Schema::new().table(users_with_id_as_key);
    let more_columns = Schema::new().table(users_with_id_and_note_as_key);
    let nullable = Schema::new().table(users_with_id_as_key_and_optional_note);
    assert_refused(
        "a_nullable_column_added_to_a_primary_key",
        &base,
        [&[(more_columns, &[])], &[(nullable, &[])]],
        &[CONFLICT],
    );
}

// `DROP NOT NULL` can run while the key is there.
#[test]
fn a_primary_key_that_a_branch_has_only_for_a_time_is_refused() {
    assert_refused(
        "a_primary_key_for_a_time",
        &required(),
        [
            &[(with_key(), &[]), (required(), &[])],
            &[(optional(), &[])],
        ],
        &[CONFLICT],
    );
}

// The key can come between the two migrations of the other branch.
#[test]
fn a_column_that_is_nullable_again_at_the_end_is_refused() {
    assert_refused(
        "a_column_that_is_nullable_again",
        &optional(),
        [
            &[(with_key(), &[])],
            &[(required(), &[]), (optional(), &[])],
        ],
        &[CONFLICT],
    );
}

#[tokio::test]
async fn a_new_primary_key_on_a_column_that_the_other_branch_makes_required_is_merged() {
    assert_merged(
        "a_new_primary_key_on_a_required_column",
        &optional(),
        [&[(with_key(), &[])], &[(required(), &[])]],
        &with_key(),
    )
    .await;
}

#[tokio::test]
async fn a_new_primary_key_beside_a_nullable_column_is_merged() {
    assert_merged(
        "a_new_primary_key_beside_a_nullable_column",
        &required(),
        [
            &[(with_key(), &[])],
            &[(Schema::new().table(users_with_optional_city), &[])],
        ],
        &Schema::new().table(users_with_note_as_key_and_optional_city),
    )
    .await;
}

#[tokio::test]
async fn a_new_primary_key_on_a_column_that_gets_another_type_is_merged() {
    let optional_id = Schema::new().table(users_with_optional_id);
    let optional_long_id = Schema::new().table(users_with_optional_long_id);
    let long_id = Schema::new().table(users_with_long_id);
    let cases = [
        ("required", required(), long_id),
        ("nullable", optional_id, optional_long_id),
    ];
    for (case, base, new_type) in cases {
        assert_merged(
            &format!("a_new_primary_key_on_a_column_with_another_type_{case}"),
            &base,
            [
                &[(Schema::new().table(users_with_id_as_key), &[])],
                &[(new_type, &[])],
            ],
            &Schema::new().table(users_with_long_id_as_key),
        )
        .await;
    }
}

#[tokio::test]
async fn a_new_primary_key_of_another_table_with_the_same_column_name_is_merged() {
    assert_merged(
        "a_new_primary_key_of_another_table",
        &required().table(tags),
        [
            &[(required().table(tags_with_key), &[])],
            &[(optional().table(tags), &[])],
        ],
        &optional().table(tags_with_key),
    )
    .await;
}
