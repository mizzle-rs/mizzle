//! `generate --merge` when one git branch renames a column, an enum or a sequence, and the other
//! one adds SQL that names it. Drizzle has no test for this. The same for a renamed table is in
//! `merge_views_of_renamed_tables.rs`.

#![expect(
    dead_code,
    reason = "nothing reads the rows of a table here, only its columns are used"
)]

mod git_branches;
mod migration;
mod migrations_folder;

use git_branches::{Branch, assert_merged, assert_refused};
use mizzle::prelude::*;
use mizzle::{Index, IntoSchemaTable, Schema, Sequence, View, define};

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    age: i32,
}

/// `users` where `age` has another name.
#[derive(Table)]
#[table(name = "users", ident = users_with_years)]
struct UserWithYears {
    id: i32,
    years: i32,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_score)]
struct UserWithScore {
    id: i32,
    age: i32,
    #[column(generated = sql!("{} * 2", users_with_score.age))]
    score: i32,
}

/// `users` with its new name.
#[derive(Table)]
#[table(name = "people")]
struct Person {
    id: i32,
    age: i32,
}

/// Its column has the name of one of `users`.
#[derive(Table)]
#[table(name = "pets")]
struct Pet {
    age: i32,
}

#[derive(Table)]
#[table(name = "pets", ident = pets_with_years)]
struct PetWithYears {
    years: i32,
}

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "role")]
enum Role {
    Admin,
}

/// `role` with its new name.
#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "user_role")]
enum UserRole {
    Admin,
}

/// `role` in another Postgres schema.
#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(schema = "crm", name = "role")]
enum CrmRole {
    Admin,
}

#[derive(Table)]
#[table(name = "members")]
struct Member {
    kind: Role,
    note: String,
}

#[derive(Table)]
#[table(name = "members", ident = members_with_user_role)]
struct MemberWithUserRole {
    kind: UserRole,
    note: String,
}

#[derive(Table)]
#[table(name = "members", ident = members_with_crm_role)]
struct MemberWithCrmRole {
    kind: CrmRole,
    note: String,
}

/// No column has the enum, so it is removed.
#[derive(Table)]
#[table(name = "members", ident = members_without_kind)]
struct MemberWithoutKind {
    note: String,
}

#[derive(Table)]
#[table(name = "members", ident = members_with_default)]
struct MemberWithDefault {
    kind: Role,
    #[column(default = sql!("('admin'::role)::text"))]
    note: String,
}

#[derive(Table)]
#[table(name = "invoices")]
struct Invoice {
    number: i64,
}

#[derive(Table)]
#[table(name = "invoices", ident = invoices_with_default)]
struct InvoiceWithDefault {
    #[column(default = sql!("nextval('invoice_numbers')"))]
    number: i64,
}

#[derive(Table)]
#[table(view, name = "some_ids")]
struct SomeId {
    id: i32,
}

const TO_YEARS: &[&str] = &["--rename", "column", "public.users.age", "years"];
const BACK_TO_AGE: &[&str] = &["--rename", "column", "public.users.years", "age"];
const TO_USER_ROLE: &[&str] = &["--rename", "enum", "public.role", "user_role"];
const TO_BILL_NUMBERS: &[&str] = &[
    "--rename",
    "sequence",
    "public.invoice_numbers",
    "bill_numbers",
];

/// The state with this one table.
fn only(table: impl IntoSchemaTable) -> Schema {
    Schema::new().table(table)
}

fn adults() -> Schema {
    only(define(users).check("adult", gt(users.age, 17)))
}

/// The text keeps the name `age` when the column in the code gets another one.
fn ids_of_adults() -> View {
    View::new(some_ids, sql!("select id from users where age > 17"))
}

fn ids_with_a_role() -> View {
    let query = sql!("select 1 as id where 'admin'::role is not null");
    View::new(some_ids, query)
}

fn conflict(renamed: &str, user: &str) -> String {
    format!("{renamed}, which is removed or renamed, and {user}")
}

// The migration that names the column fails where the rename ran before it.
#[test]
fn new_sql_that_names_a_renamed_column_is_refused() {
    let typed_view = View::new(
        some_ids,
        select((users.id,)).from(users).where_(gt(users.age, 17)),
    );
    let expression = Index::on(sql!(i32, "({} + 1)", users.age)).name("by_age");
    let condition = Index::on(users.id).name("by_age").where_(gt(users.age, 17));
    let cases = [
        (
            "view",
            only(users).view(ids_of_adults()),
            "view `public.some_ids`",
        ),
        (
            "typed_view",
            only(users).view(typed_view),
            "view `public.some_ids`",
        ),
        ("check", adults(), "check `public.users.adult`"),
        (
            "index_expression",
            only(define(users).index(expression)),
            "index `public.users.by_age`",
        ),
        (
            "index_condition",
            only(define(users).index(condition)),
            "index `public.users.by_age`",
        ),
        (
            "generated",
            only(users_with_score),
            "column `public.users.score`",
        ),
    ];
    for (case, new, user) in cases {
        assert_refused(
            &format!("new_sql_that_names_a_renamed_column_{case}"),
            &only(users),
            [&[(new, &[])], &[(only(users_with_years), TO_YEARS)]],
            &[&conflict("column `public.users.age`", user)],
        );
    }
}

// These have no SQL of their own, but a list of columns.
#[test]
fn a_new_index_or_constraint_on_a_renamed_column_is_refused() {
    let cases = [
        (
            "index",
            only(define(users).index(Index::on(users.age).name("by_age"))),
            "index `public.users.by_age`",
        ),
        (
            "unique",
            only(define(users).unique(users.age)),
            "unique constraint `public.users.users_age_key`",
        ),
    ];
    for (case, new, user) in cases {
        assert_refused(
            &format!("a_new_constraint_on_a_renamed_column_{case}"),
            &only(users),
            [&[(new, &[])], &[(only(users_with_years), TO_YEARS)]],
            &[&conflict("column `public.users.age`", user)],
        );
    }
}

#[test]
fn a_new_foreign_key_that_names_a_renamed_column_or_table_is_refused() {
    let base = || only(define(users).unique(users.age)).table(pets);
    let new_key = || {
        let key = define(pets).foreign_key(pets.age, users.age);
        only(define(users).unique(users.age)).table(key)
    };
    let years = only(define(users_with_years).unique(users_with_years.years)).table(pets);
    let with_people = only(define(people).unique(people.age)).table(pets);
    let own_years = only(define(users).unique(users.age)).table(pets_with_years);
    let to_people: &[&str] = &["--rename", "table", "public.users", "people"];
    let own_to_years: &[&str] = &["--rename", "column", "public.pets.age", "years"];
    let cases = [
        ("column", years, TO_YEARS, "column `public.users.age`"),
        (
            "own_column",
            own_years,
            own_to_years,
            "column `public.pets.age`",
        ),
        ("table", with_people, to_people, "table `public.users`"),
    ];
    for (case, renamed, rename, target) in cases {
        let key = "foreign key `public.pets.pets_age_users_age_fkey`";
        assert_refused(
            &format!("a_new_foreign_key_that_names_a_renamed_{case}"),
            &base(),
            [&[(new_key(), &[])], &[(renamed, rename)]],
            &[&conflict(target, key)],
        );
    }
}

#[test]
fn a_check_that_begins_to_name_a_renamed_column_is_refused() {
    let by_id = || only(define(users).check("adult", gt(users.id, 17)));
    let renamed = only(define(users_with_years).check("adult", gt(users_with_years.id, 17)));
    assert_refused(
        "a_check_that_begins_to_name_a_renamed_column",
        &by_id(),
        [&[(adults(), &[])], &[(renamed, TO_YEARS)]],
        &[&conflict(
            "column `public.users.age`",
            "check `public.users.adult`",
        )],
    );
}

// The migration of the check can run between the two renames, or the rename between the two
// migrations of the check.
#[test]
fn a_check_or_a_new_name_that_is_there_only_for_a_time_is_refused() {
    let cases: [(&str, Branch<'_>, Branch<'_>); 2] = [
        (
            "name",
            &[(adults(), &[])],
            &[
                (only(users_with_years), TO_YEARS),
                (only(users), BACK_TO_AGE),
            ],
        ),
        (
            "check",
            &[(adults(), &[]), (only(users), &[])],
            &[(only(users_with_years), TO_YEARS)],
        ),
    ];
    for (case, ours, theirs) in cases {
        assert_refused(
            &format!("a_renamed_column_only_for_a_time_{case}"),
            &only(users),
            [ours, theirs],
            &[&conflict(
                "column `public.users.age`",
                "check `public.users.adult`",
            )],
        );
    }
}

#[test]
fn new_sql_that_names_a_renamed_enum_is_refused() {
    let is_admin = || sql!("note = ('admin'::role)::text");
    let condition = Index::on(members.note).name("admins").where_(is_admin());
    let cases = [
        (
            "view",
            only(members).view(ids_with_a_role()),
            "view `public.some_ids`",
        ),
        (
            "check",
            only(define(members).check("admin", is_admin())),
            "check `public.members.admin`",
        ),
        (
            "index_condition",
            only(define(members).index(condition)),
            "index `public.members.admins`",
        ),
        (
            "default",
            only(members_with_default),
            "column `public.members.note`",
        ),
    ];
    for (case, new, user) in cases {
        assert_refused(
            &format!("new_sql_that_names_a_renamed_enum_{case}"),
            &only(members),
            [
                &[(new, &[])],
                &[(only(members_with_user_role), TO_USER_ROLE)],
            ],
            &[&conflict("enum `public.role`", user)],
        );
    }
}

#[test]
fn a_new_view_that_names_a_moved_or_removed_enum_is_refused() {
    let to_crm: &[&str] = &["--rename", "enum", "public.role", "crm.role"];
    let confirm: &[&str] = &["--confirm-data-loss", "column", "public.members.kind"];
    let cases = [
        ("moved", only(members_with_crm_role), to_crm),
        ("removed", only(members_without_kind), confirm),
    ];
    for (case, changed, args) in cases {
        assert_refused(
            &format!("a_new_view_that_names_an_enum_{case}"),
            &only(members),
            [
                &[(only(members).view(ids_with_a_role()), &[])],
                &[(changed, args)],
            ],
            &[&conflict("enum `public.role`", "view `public.some_ids`")],
        );
    }
}

// `nextval` takes the name of the sequence as a text.
#[test]
fn new_sql_that_names_a_renamed_sequence_is_refused() {
    let numbers = || Sequence::new("invoice_numbers");
    let base = || only(invoices).sequence(numbers());
    let last_number = sql!("select last_value::int as id from invoice_numbers");
    let cases = [
        (
            "default",
            only(invoices_with_default).sequence(numbers()),
            "column `public.invoices.number`",
        ),
        (
            "view",
            base().view(View::new(some_ids, last_number)),
            "view `public.some_ids`",
        ),
    ];
    for (case, new, user) in cases {
        let renamed = only(invoices).sequence(Sequence::new("bill_numbers"));
        assert_refused(
            &format!("new_sql_that_names_a_renamed_sequence_{case}"),
            &base(),
            [&[(new, &[])], &[(renamed, TO_BILL_NUMBERS)]],
            &[&conflict("sequence `public.invoice_numbers`", user)],
        );
    }
}

// `age` of `pets` keeps its name.
#[tokio::test]
async fn new_sql_that_does_not_name_the_renamed_column_is_merged() {
    let old_pets = || define(pets).check("old", gt(pets.age, 10));
    let ages = || View::new(some_ids, sql!("select age as id from pets"));
    let new = only(define(users).check("known", gt(users.id, 0)))
        .table(old_pets())
        .view(ages());
    let both = only(define(users_with_years).check("known", gt(users_with_years.id, 0)))
        .table(old_pets())
        .view(ages());
    assert_merged(
        "new_sql_that_does_not_name_the_renamed_column",
        &only(users).table(pets),
        [
            &[(new, &[])],
            &[(only(users_with_years).table(pets), TO_YEARS)],
        ],
        &both,
    )
    .await;
}

// `DROP CONSTRAINT` works before and after the rename.
#[tokio::test]
async fn a_removed_check_that_names_a_renamed_column_is_merged() {
    assert_merged(
        "a_removed_check_that_names_a_renamed_column",
        &only(define(users).check("adult", sql!("age > 17"))),
        [
            &[(only(users), &[])],
            &[(
                only(define(users_with_years).check("adult", sql!("age > 17"))),
                TO_YEARS,
            )],
        ],
        &only(users_with_years),
    )
    .await;
}

// The word in the text is a label or a note, and not the type.
#[tokio::test]
async fn new_sql_with_the_name_of_a_renamed_enum_in_a_text_is_merged() {
    assert_merged(
        "new_sql_with_the_name_of_a_renamed_enum_in_a_text",
        &only(members),
        [
            &[(
                only(define(members).check("noted", sql!("note <> 'role'"))),
                &[],
            )],
            &[(only(members_with_user_role), TO_USER_ROLE)],
        ],
        &only(define(members_with_user_role).check("noted", sql!("note <> 'role'"))),
    )
    .await;
}
