//! `generate --merge` when one git branch renames or removes a label of an enum, and the other
//! one adds SQL that names the label or the enum. Drizzle has no test for this. New columns of
//! the enum are in `merge.rs` and `renamed_labels.rs`.

#![expect(
    dead_code,
    reason = "nothing reads the rows of a table here, only its columns are used"
)]

mod git_branches;
mod migration;
mod migrations_folder;

use git_branches::{Branch, assert_merged, assert_refused};
use mizzle::prelude::*;
use mizzle::{Index, IntoSchemaTable, Schema, View, array_contains, define};

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "role")]
enum Role {
    Admin,
    Guest,
}

/// `Admin` has the new name `Boss`.
#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "role")]
enum RoleWithBoss {
    Boss,
    Guest,
}

/// `RoleWithBoss` where the enum has a new name too.
#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "user_role")]
enum UserRole {
    Boss,
    Guest,
}

/// The label `guest` is gone, so the enum is created again.
#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "role")]
enum RoleWithoutGuest {
    Admin,
}

#[derive(Table)]
#[table(name = "members")]
struct Member {
    kind: Role,
    kinds: Vec<Role>,
    note: String,
}

#[derive(Table)]
#[table(name = "members", ident = members_with_boss)]
struct MemberWithBoss {
    kind: RoleWithBoss,
    kinds: Vec<RoleWithBoss>,
    note: String,
}

#[derive(Table)]
#[table(name = "members", ident = members_with_user_role)]
struct MemberWithUserRole {
    kind: UserRole,
    kinds: Vec<UserRole>,
    note: String,
}

#[derive(Table)]
#[table(name = "members", ident = members_without_guest)]
struct MemberWithoutGuest {
    kind: RoleWithoutGuest,
    kinds: Vec<RoleWithoutGuest>,
    note: String,
}

#[derive(Table)]
#[table(name = "members", ident = members_with_generated)]
struct MemberWithGenerated {
    kind: Role,
    kinds: Vec<Role>,
    note: String,
    #[column(generated = eq(members_with_generated.kind, Role::Admin))]
    is_admin: bool,
}

#[derive(Table)]
#[table(name = "members", ident = members_with_default)]
struct MemberWithDefault {
    kind: Role,
    kinds: Vec<Role>,
    #[column(default = sql!("('admin'::role)::text"))]
    note: String,
}

/// Its column has the name of one of `members`, but another type.
#[derive(Table)]
#[table(name = "pets")]
struct Pet {
    kind: String,
}

#[derive(Table)]
#[table(view, name = "some_notes")]
struct SomeNote {
    note: String,
}

#[derive(Table)]
#[table(view, name = "all_members")]
struct AnyMember {
    kind: Role,
    note: String,
}

const TO_BOSS: &[&str] = &["--rename", "label", "public.role.admin", "boss"];
const BACK_TO_ADMIN: &[&str] = &["--rename", "label", "public.role.boss", "admin"];

/// The state with this one table.
fn only(table: impl IntoSchemaTable) -> Schema {
    Schema::new().table(table)
}

fn view_of_admins() -> View {
    let admins = eq(members.kind, Role::Admin);
    View::new(
        some_notes,
        select((members.note,)).from(members).where_(admins),
    )
}

/// It names the enum and no column of it.
fn view_with_a_cast() -> View {
    View::new(some_notes, sql!("select ('admin'::role)::text as note"))
}

fn check_for_admins() -> Schema {
    only(define(members).check("known", ne(members.kind, Role::Admin)))
}

fn with_a_changed_label(user: &str) -> String {
    format!("enum `public.role`, which has a removed, moved or renamed label, and {user}")
}

const VIEW: &str = "view `public.some_notes`";
const CHECK: &str = "check `public.members.known`";

// The migration with the old label fails where the rename ran before it.
#[test]
fn new_sql_with_a_renamed_label_is_refused() {
    let condition = Index::on(members.note)
        .name("admins")
        .where_(eq(members.kind, Role::Admin));
    let in_array = array_contains(members.kinds, [Role::Guest, Role::Admin]);
    let cases = [
        ("view", only(members).view(view_of_admins()), VIEW),
        ("cast", only(members).view(view_with_a_cast()), VIEW),
        ("check", check_for_admins(), CHECK),
        (
            "array",
            only(define(members).check("known", in_array)),
            CHECK,
        ),
        (
            "index",
            only(define(members).index(condition)),
            "index `public.members.admins`",
        ),
        (
            "generated",
            only(members_with_generated),
            "column `public.members.is_admin`",
        ),
        (
            "default",
            only(members_with_default),
            "column `public.members.note`",
        ),
    ];
    for (case, new, user) in cases {
        assert_refused(
            &format!("new_sql_with_a_renamed_label_{case}"),
            &only(members),
            [&[(new, &[])], &[(only(members_with_boss), TO_BOSS)]],
            &[&with_a_changed_label(user)],
        );
    }
}

// The rename of the enum alone is no conflict with `kind = 'admin'`.
#[test]
fn a_label_that_is_renamed_together_with_its_enum_is_refused() {
    let renames: &[&str] = &[
        "--rename",
        "enum",
        "public.role",
        "user_role",
        "--rename",
        "label",
        "public.user_role.admin",
        "boss",
    ];
    assert_refused(
        "a_label_that_is_renamed_together_with_its_enum",
        &only(members),
        [
            &[(check_for_admins(), &[])],
            &[(only(members_with_user_role), renames)],
        ],
        &[&format!(
            "enum `public.user_role`, which has a removed, moved or renamed label, and {CHECK}"
        )],
    );
}

// The migration of the check can run between the two renames, or the rename between the two
// migrations of the check.
#[test]
fn a_check_or_a_label_that_is_there_only_for_a_time_is_refused() {
    let cases: [(&str, Branch<'_>, Branch<'_>); 2] = [
        (
            "label",
            &[(check_for_admins(), &[])],
            &[
                (only(members_with_boss), TO_BOSS),
                (only(members), BACK_TO_ADMIN),
            ],
        ),
        (
            "check",
            &[(check_for_admins(), &[]), (only(members), &[])],
            &[(only(members_with_boss), TO_BOSS)],
        ),
    ];
    for (case, ours, theirs) in cases {
        assert_refused(
            &format!("a_renamed_label_only_for_a_time_{case}"),
            &only(members),
            [ours, theirs],
            &[&with_a_changed_label(CHECK)],
        );
    }
}

// The new view does not name the table of the column, but a view that has the column.
#[test]
fn a_view_that_compares_a_column_of_another_view_with_a_renamed_label_is_refused() {
    let all = || View::new(all_members, sql!("select kind, note from members"));
    let admins = || {
        let query = sql!("select note from all_members where kind = 'admin'");
        View::new(some_notes, query)
    };
    let cases = [
        (
            "old",
            only(members).view(all()),
            only(members_with_boss).view(all()),
        ),
        ("new", only(members), only(members_with_boss)),
    ];
    for (case, base, renamed) in cases {
        let new = only(members).view(all()).view(admins());
        assert_refused(
            &format!("a_renamed_label_in_a_view_of_a_view_{case}"),
            &base,
            [&[(new, &[])], &[(renamed, TO_BOSS)]],
            &[&with_a_changed_label(VIEW)],
        );
    }
}

// The migration that creates the enum again cannot drop it where the new SQL ran before it.
#[test]
fn new_sql_that_casts_to_a_replaced_enum_is_refused() {
    let dropped = |entity: &str| format!("{entity}, which the other branch has to drop");
    let cases = [
        (
            "view",
            only(members).view(view_with_a_cast()),
            dropped(VIEW),
        ),
        (
            "check",
            only(define(members).check("known", sql!("note::role is not null"))),
            dropped(CHECK),
        ),
        (
            "default",
            only(members_with_default),
            with_a_changed_label("column `public.members.note`"),
        ),
    ];
    for (case, new, conflict) in cases {
        assert_refused(
            &format!("new_sql_that_casts_to_a_replaced_enum_{case}"),
            &only(members),
            [&[(new, &[])], &[(only(members_without_guest), &[])]],
            &[&conflict],
        );
    }
}

// The migration that creates the enum again would set the old default again.
#[test]
fn a_removed_default_that_casts_to_a_replaced_enum_is_refused() {
    #[derive(Table)]
    #[table(name = "members", ident = members_without_guest_with_default)]
    struct MemberWithoutGuestWithDefault {
        kind: RoleWithoutGuest,
        kinds: Vec<RoleWithoutGuest>,
        #[column(default = sql!("('admin'::role)::text"))]
        note: String,
    }
    assert_refused(
        "a_removed_default_that_casts_to_a_replaced_enum",
        &only(members_with_default),
        [
            &[(only(members), &[])],
            &[(only(members_without_guest_with_default), &[])],
        ],
        &[&with_a_changed_label("column `public.members.note`")],
    );
}

// The label that they name keeps its name, or the text is no label of the enum.
#[tokio::test]
async fn new_sql_without_the_renamed_label_is_merged() {
    let with_pets = |checked_members: Schema| {
        let query = sql!("select kind as note from pets where kind = 'admin'");
        checked_members
            .table(define(pets).check("pet", ne(pets.kind, "admin")))
            .view(View::new(some_notes, query))
    };
    let new = define(members)
        .check("no_guest", ne(members.kind, Role::Guest))
        .check("noted", ne(members.note, "admin"));
    let both = define(members_with_boss)
        .check("no_guest", ne(members_with_boss.kind, RoleWithBoss::Guest))
        .check("noted", ne(members_with_boss.note, "admin"));
    assert_merged(
        "new_sql_without_the_renamed_label",
        &only(members).table(pets),
        [
            &[(with_pets(only(new)), &[])],
            &[(only(members_with_boss).table(pets), TO_BOSS)],
        ],
        &with_pets(only(both)),
    )
    .await;
}

// `DROP CONSTRAINT` works before and after the rename.
#[tokio::test]
async fn a_removed_check_with_a_renamed_label_is_merged() {
    assert_merged(
        "a_removed_check_with_a_renamed_label",
        &only(define(members).check("known", sql!("note <> 'admin'::role::text"))),
        [
            &[(only(members), &[])],
            &[(
                only(define(members_with_boss).check("known", sql!("note <> 'admin'::role::text"))),
                TO_BOSS,
            )],
        ],
        &only(members_with_boss),
    )
    .await;
}
