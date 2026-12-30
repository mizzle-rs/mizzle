//! `generate --merge` when one git branch changes a view and the other one drops it, because
//! it creates the view again after a change under it. Drizzle has no test for this.

#![expect(
    dead_code,
    reason = "nothing reads the rows of a view here, only its columns are used"
)]

mod git_branches;
mod migration;
mod migrations_folder;

use git_branches::{Branch, MERGE, assert_merged, two_branches};
use migrations_folder::Folder;
use mizzle::prelude::*;
use mizzle::{MaterializedView, Schema, View, ViewOptions};

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    age: i32,
}

/// `users` where `age` has another type.
#[derive(Table)]
#[table(name = "users", ident = users_with_long_age)]
struct UserWithLongAge {
    id: i32,
    age: i64,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_long_id)]
struct UserWithLongId {
    id: i64,
    age: i32,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_long_columns)]
struct UserWithLongColumns {
    id: i64,
    age: i64,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_years)]
struct UserWithYears {
    id: i32,
    years: i32,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_note)]
struct UserWithNote {
    id: i32,
    age: i32,
    note: Option<String>,
}

#[derive(Table)]
#[table(name = "users", ident = users_without_age)]
struct UserWithoutAge {
    id: i32,
}

#[derive(Table)]
#[table(name = "tags")]
struct Tag {
    id: i32,
}

#[derive(Table)]
#[table(view, name = "adults")]
struct Adult {
    id: i32,
}

/// It reads `adults`.
#[derive(Table)]
#[table(view, name = "first_adults")]
struct FirstAdult {
    id: i32,
}

const INVOKER: ViewOptions = ViewOptions {
    check_option: None,
    security_barrier: None,
    security_invoker: Some(true),
};

const CONFIRM_AGE: &[&str] = &["--confirm-data-loss", "column", "public.users.age"];

fn schema() -> Schema {
    Schema::new()
}

fn adults_from_18() -> View {
    View::new(adults, sql!("select id from users where age > 17"))
}

fn adults_from_21() -> View {
    View::new(adults, sql!("select id from users where age > 20"))
}

/// It does not use the column `age`.
fn adults_by_id() -> View {
    View::new(adults, sql!("select id from users where id > 17"))
}

fn every_user() -> View {
    View::new(adults, sql!("select * from users"))
}

fn first_adults_view() -> View {
    View::new(first_adults, sql!("select id from adults where id < 10"))
}

/// Checks that `generate --merge` names exactly these views, whichever branch is newer.
fn assert_refused(test: &str, base: &Schema, branches: [Branch<'_>; 2], views: &[&str]) {
    let line = |view: &&str| format!("view `public.{view}`, which the other branch has to drop");
    let lines: Vec<String> = views.iter().map(line).collect();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    git_branches::assert_refused(test, base, branches, &lines);
}

// The migration of the new type writes the view as it was, so the change would be gone where
// it runs last. Or it cannot drop a view that is gone already.
#[test]
fn a_changed_view_over_a_column_with_another_type_is_refused() {
    let base = schema().table(users).view(adults_from_18());
    let new_type = schema().table(users_with_long_age).view(adults_from_18());
    let cases = [
        (
            "option",
            schema().table(users).view(adults_from_18().with(INVOKER)),
        ),
        ("query", schema().table(users).view(adults_from_21())),
        ("removed", schema().table(users)),
        (
            "query_without_the_column",
            schema().table(users).view(adults_by_id()),
        ),
        (
            "materialized_without_the_column",
            schema().table(users).view(MaterializedView::new(
                adults,
                sql!("select id from users where id > 17"),
            )),
        ),
    ];
    for (case, changed) in cases {
        assert_refused(
            &format!("a_changed_view_over_a_changed_column_{case}"),
            &base,
            [&[(changed, &[])], &[(new_type.clone(), &[])]],
            &["adults"],
        );
    }
}

// Postgres cannot change the column where the new query ran first.
#[test]
fn a_view_that_begins_to_use_a_changed_column_is_refused() {
    let base = schema().table(users).view(adults_by_id());
    let changed = schema().table(users).view(adults_from_18());
    let new_type = schema().table(users_with_long_age).view(adults_by_id());
    assert_refused(
        "a_view_that_begins_to_use_a_changed_column",
        &base,
        [&[(changed, &[])], &[(new_type, &[])]],
        &["adults"],
    );
}

#[test]
fn a_changed_view_that_reads_a_changed_view_is_refused() {
    let base = schema()
        .table(users)
        .view(adults_from_18())
        .view(first_adults_view());
    let option = schema()
        .table(users)
        .view(adults_from_18())
        .view(first_adults_view().with(INVOKER));
    let query = schema()
        .table(users)
        .view(adults_from_21())
        .view(first_adults_view());
    assert_refused(
        "a_changed_view_that_reads_a_changed_view",
        &base,
        [&[(option, &[])], &[(query, &[])]],
        &["first_adults"],
    );
}

// The other branch does not know the view, so Postgres refuses its migration where the view
// exists already. A `*` gets no new column there, and nothing says so.
#[test]
fn a_new_view_over_something_that_changes_is_refused() {
    let base = || schema().table(users);
    let cases = [
        (
            "type",
            adults_from_18(),
            schema().table(users_with_long_age),
        ),
        (
            "new_column_of_a_star",
            every_user(),
            schema().table(users_with_note),
        ),
    ];
    for (case, view, changed) in cases {
        assert_refused(
            &format!("a_new_view_over_something_that_changes_{case}"),
            &base(),
            [&[(base().view(view), &[])], &[(changed, &[])]],
            &["adults"],
        );
    }
}

#[test]
fn a_new_view_over_something_that_is_removed_is_refused() {
    let base = || schema().table(users);
    let confirm_users: &[&str] = &["--confirm-data-loss", "table", "public.users"];
    let cases = [
        (
            "column `public.users.age`",
            schema().table(users_without_age),
            CONFIRM_AGE,
        ),
        ("table `public.users`", schema().table(tags), confirm_users),
    ];
    for (removed, changed, args) in cases {
        git_branches::assert_refused(
            "a_new_view_over_something_that_is_removed",
            &base(),
            [&[(base().view(adults_from_18()), &[])], &[(changed, args)]],
            &[&format!(
                "{removed}, which is removed or renamed, and view `public.adults`"
            )],
        );
    }
}

#[test]
fn a_new_view_that_reads_a_changed_or_removed_view_is_refused() {
    let base = || schema().table(users).view(adults_from_18());
    let cases = [
        ("query", schema().table(users).view(adults_from_21())),
        // The other branch changes nothing in `adults`, but creates it again.
        (
            "created_again",
            schema().table(users_with_long_age).view(adults_from_18()),
        ),
    ];
    for (case, changed) in cases {
        let new_view = base().view(first_adults_view());
        assert_refused(
            &format!("a_new_view_that_reads_a_changed_view_{case}"),
            &base(),
            [&[(new_view, &[])], &[(changed, &[])]],
            &["first_adults"],
        );
    }

    let new_view = base().view(first_adults_view());
    git_branches::assert_refused(
        "a_new_view_that_reads_a_removed_view",
        &base(),
        [&[(new_view, &[])], &[(schema().table(users), &[])]],
        &["view `public.adults`, which is removed or renamed, and view `public.first_adults`"],
    );
}

// Only the renames in the snapshot of the other branch say that it creates the view again.
#[test]
fn a_changed_view_over_a_renamed_column_of_its_star_is_refused() {
    let base = schema().table(users).view(every_user());
    let option = schema().table(users).view(every_user().with(INVOKER));
    let renamed = schema().table(users_with_years).view(every_user());
    let rename: &[&str] = &["--rename", "column", "public.users.age", "years"];
    assert_refused(
        "a_changed_view_over_a_renamed_column",
        &base,
        [&[(option, &[])], &[(renamed, rename)]],
        &["adults"],
    );
}

// The branch ends where it began, but each of its migrations creates the view again.
#[test]
fn every_migration_of_a_branch_counts() {
    let base = || schema().table(users).view(adults_from_18());
    let option = schema().table(users).view(adults_from_18().with(INVOKER));
    let new_type = schema().table(users_with_long_age).view(adults_from_18());
    assert_refused(
        "every_migration_of_a_branch_counts",
        &base(),
        [&[(option, &[])], &[(new_type, &[]), (base(), &[])]],
        &["adults"],
    );
}

// The migration of the new type can run between the two migrations of the other branch. The
// view is then not as it is at the end of that branch: it uses the column, or is gone.
#[test]
fn every_state_of_a_view_in_its_branch_counts() {
    let no_view = || schema().table(users);
    let with_age = || no_view().view(adults_from_18());
    let by_id = || no_view().view(adults_by_id());
    let long_age = || schema().table(users_with_long_age);
    let cases = [
        ("new_then_changed", no_view(), with_age(), by_id()),
        ("new_then_removed", no_view(), with_age(), no_view()),
        ("changed_and_back", by_id(), with_age(), by_id()),
        ("removed_and_back", with_age(), no_view(), with_age()),
    ];
    for (case, base, first, second) in cases {
        let new_type = base.views().iter().cloned().fold(long_age(), Schema::view);
        assert_refused(
            &format!("every_state_of_a_view_counts_{case}"),
            &base,
            [&[(first, &[]), (second, &[])], &[(new_type, &[])]],
            &["adults"],
        );
    }
}

// A branch that ends where it began changed the view too.
#[test]
fn a_view_that_both_branches_change_is_one_line_also_when_one_changes_it_back() {
    let without = || schema().table(users);
    let base = || without().view(adults_from_18());
    let option = || without().view(adults_from_18().with(INVOKER));
    let query = || without().view(adults_from_21());
    let cases: [(&str, Branch<'_>, Branch<'_>); 2] = [
        (
            "query",
            &[(option(), &[])],
            &[(query(), &[]), (base(), &[])],
        ),
        (
            "removed",
            &[(without(), &[]), (base(), &[])],
            &[(without(), &[]), (base(), &[])],
        ),
    ];
    for (case, ours, theirs) in cases {
        git_branches::assert_refused(
            &format!("a_view_that_is_changed_back_{case}"),
            &base(),
            [ours, theirs],
            &["view `public.adults`, which both branches changed"],
        );
    }
}

// The late branch is compared with both branches that an earlier merge joined.
#[test]
fn a_migration_behind_an_earlier_merge_counts() {
    let base = schema().table(users).view(adults_from_18());
    let new_type = schema().table(users_with_long_age).view(adults_from_18());
    let new_table = schema().table(users).view(adults_from_18()).table(tags);
    let (folder, names) = two_branches(
        "a_migration_behind_an_earlier_merge",
        &base,
        [&[(new_type.clone(), &[])], &[(new_table, &[])]],
    );
    folder.run(&new_type.table(tags), &MERGE).unwrap();
    for migration in folder.migrations() {
        if migration != names[0] {
            folder.move_to_other_branch(&migration);
        }
    }
    let option = schema().table(users).view(adults_from_18().with(INVOKER));
    folder.generate(&option, "late");
    folder.bring_other_branches_back();

    let error = folder.run(&option, &MERGE).unwrap_err();

    let line = "\n- view `public.adults`, which the other branch has to drop\n";
    assert!(error.contains(line), "{error}");
}

#[test]
fn a_view_that_both_branches_change_is_one_line() {
    let base = schema().table(users).view(adults_from_18());
    let option = schema().table(users).view(adults_from_18().with(INVOKER));
    let query = schema().table(users).view(adults_from_21());
    let (folder, _) = two_branches(
        "a_view_that_both_branches_change",
        &base,
        [&[(option, &[])], &[(query, &[])]],
    );

    let error = folder.run(&base, &MERGE).unwrap_err();

    let line = ":\n- view `public.adults`, which both branches changed\n\n";
    assert!(error.contains(line), "{error}");
}

#[tokio::test]
async fn a_changed_view_and_a_change_that_it_does_not_use_are_merged() {
    let base = schema().table(users).view(adults_by_id());
    let option = schema().table(users).view(adults_by_id().with(INVOKER));
    let new_type = schema().table(users_with_long_age).view(adults_by_id());
    let both = schema()
        .table(users_with_long_age)
        .view(adults_by_id().with(INVOKER));
    assert_merged(
        "a_changed_view_and_another_column",
        &base,
        [&[(option, &[])], &[(new_type, &[])]],
        &both,
    )
    .await;
}

// The migration before both branches created the view again, which is no conflict.
#[test]
fn a_shared_migration_does_not_count() {
    let folder = Folder::new("a_shared_migration_does_not_count");
    folder.generate(&schema().table(users).view(adults_from_18()), "base");
    let shared = || schema().table(users_with_long_age).view(adults_from_18());
    folder.generate(&shared(), "shared");
    let ours = folder.generate(&shared().table(tags), "ours");
    folder.move_to_other_branch(&ours);
    let option = schema()
        .table(users_with_long_age)
        .view(adults_from_18().with(INVOKER));
    folder.generate(&option, "theirs");
    folder.bring_other_branches_back();

    folder.run(&option.table(tags), &MERGE).unwrap();
}

// Each branch writes the view as it was, and neither changed it.
#[tokio::test]
async fn a_view_that_both_branches_create_again_is_merged() {
    let base = schema().table(users).view(adults_from_18());
    let long_age = schema().table(users_with_long_age).view(adults_from_18());
    let long_id = schema().table(users_with_long_id).view(adults_from_18());
    let both = schema()
        .table(users_with_long_columns)
        .view(adults_from_18());
    assert_merged(
        "a_view_that_both_branches_create_again",
        &base,
        [&[(long_age, &[])], &[(long_id, &[])]],
        &both,
    )
    .await;
}
