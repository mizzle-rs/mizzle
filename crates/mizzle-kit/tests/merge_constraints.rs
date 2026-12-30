//! `generate --merge` when one git branch changes a constraint, an index or a generated column,
//! and the other one drops it, because it creates it again after a change of what it uses.
//! Drizzle has no test for this. The same for a view is in `merge_views.rs`.

mod git_branches;
mod migration;
mod migrations_folder;

use git_branches::{Branch, MERGE, assert_merged, two_branches};
use mizzle::prelude::*;
use mizzle::{
    Index, IntoSchemaTable, References, ReferentialAction, Schema, UniqueConstraint, define,
};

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
#[table(name = "users", ident = users_with_age_as_key)]
struct UserWithAgeAsKey {
    id: i32,
    #[column(primary_key)]
    age: i32,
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
#[table(name = "users", ident = users_without_age)]
struct UserWithoutAge {
    id: i32,
}

/// `users` with a generated column that uses `age`.
#[derive(Table)]
#[table(name = "users", ident = users_with_score)]
struct UserWithScore {
    id: i32,
    age: i32,
    #[column(generated = sql!("{} * 2", users_with_score.age))]
    score: i32,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_score_in_key)]
struct UserWithScoreInKey {
    #[column(primary_key)]
    id: i32,
    age: i32,
    #[column(primary_key, generated = sql!("{} * 2", users_with_score_in_key.age))]
    score: i32,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_other_score)]
struct UserWithOtherScore {
    id: i32,
    age: i32,
    #[column(generated = sql!("{} * 3", users_with_other_score.age))]
    score: i32,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_plain_score)]
struct UserWithPlainScore {
    id: i32,
    age: i32,
    score: i32,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_score_and_long_age)]
struct UserWithScoreAndLongAge {
    id: i32,
    age: i64,
    #[column(generated = sql!("{} * 2", users_with_score_and_long_age.age))]
    score: i32,
}

/// `users` where `age` is generated.
#[derive(Table)]
#[table(name = "users", ident = users_with_generated_age)]
struct UserWithGeneratedAge {
    id: i32,
    #[column(generated = sql!("{} * 2", users_with_generated_age.id))]
    age: i32,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    user_id: i32,
}

#[derive(Table)]
#[table(name = "orders", ident = orders_with_long_id)]
struct OrderWithLongId {
    user_id: i64,
}

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "role")]
enum Role {
    Admin,
    Guest,
}

#[derive(Table)]
#[table(name = "members")]
struct Member {
    role: Role,
}

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "role")]
enum OnlyAdmin {
    Admin,
}

#[derive(Table)]
#[table(name = "members", ident = members_with_one_role)]
struct MemberWithOneRole {
    role: OnlyAdmin,
}

/// The state with this one table.
fn only(table: impl IntoSchemaTable) -> Schema {
    Schema::new().table(table)
}

/// Checks that `generate --merge` refuses only `dropped`, whichever branch is newer.
fn assert_refused(test: &str, base: &Schema, branches: [Branch<'_>; 2], dropped: &str) {
    let line = format!("{dropped}, which the other branch has to drop");
    git_branches::assert_refused(test, base, branches, &[&line]);
}

// The migration of the new type writes the check as it was, so the change would be gone where
// it runs last. Or it drops a check that is gone already.
#[test]
fn a_changed_check_on_a_column_with_another_type_is_refused() {
    let without = || only(users);
    let from_18 = || only(define(users).check("adult", gt(users.age, 17)));
    let from_21 = || only(define(users).check("adult", gt(users.age, 20)));
    let by_id = || only(define(users).check("adult", gt(users.id, 17)));

    let long_age = || define(users_with_long_age);
    let long_without = || only(long_age());
    let long_from_18 = || only(long_age().check("adult", gt(users_with_long_age.age, 17)));
    let long_by_id = || only(long_age().check("adult", gt(users_with_long_age.id, 17)));

    let cases = [
        ("changed", from_18(), from_21(), long_from_18()),
        ("removed", from_18(), without(), long_from_18()),
        ("new", without(), from_18(), long_without()),
        ("uses_another_column", from_18(), by_id(), long_from_18()),
        ("begins_to_use_it", by_id(), from_18(), long_by_id()),
    ];
    for (case, base, changed, new_type) in cases {
        assert_refused(
            &format!("a_changed_check_{case}"),
            &base,
            [&[(changed, &[])], &[(new_type, &[])]],
            "check `public.users.adult`",
        );
    }
}

#[test]
fn a_changed_index_with_an_expression_of_a_changed_column_is_refused() {
    let without = || only(users);
    let condition = |age| {
        let index = Index::on(users.id).name("adults");
        only(define(users).index(index.where_(gt(users.age, age))))
    };
    let expression = || {
        let index = Index::on(sql!(i32, "({} + 1)", users.age)).name("adults");
        only(define(users).index(index))
    };
    let long_without = || only(users_with_long_age);
    let long_condition = || {
        let index = Index::on(users_with_long_age.id).name("adults");
        let index = index.where_(gt(users_with_long_age.age, 17));
        only(define(users_with_long_age).index(index))
    };

    let cases = [
        ("condition", condition(17), condition(20), long_condition()),
        ("removed", condition(17), without(), long_condition()),
        ("new_condition", without(), condition(17), long_without()),
        ("new_expression", without(), expression(), long_without()),
    ];
    for (case, base, changed, new_type) in cases {
        assert_refused(
            &format!("a_changed_index_{case}"),
            &base,
            [&[(changed, &[])], &[(new_type, &[])]],
            "index `public.users.adults`",
        );
    }
}

// The plain column is the worst case: the migration of the new type would drop its values.
#[test]
fn a_changed_generated_column_that_uses_a_changed_column_is_refused() {
    let confirm: &[&str] = &["--confirm-data-loss", "column", "public.users.score"];
    let score = || only(users_with_score);
    let long_age = || only(users_with_score_and_long_age);
    let cases: [(&str, Schema, Schema, &[&str], Schema); 4] = [
        (
            "changed",
            score(),
            only(users_with_other_score),
            &[],
            long_age(),
        ),
        (
            "plain",
            score(),
            only(users_with_plain_score),
            &[],
            long_age(),
        ),
        ("removed", score(), only(users), confirm, long_age()),
        ("new", only(users), score(), &[], only(users_with_long_age)),
    ];
    for (case, base, changed, args, new_type) in cases {
        assert_refused(
            &format!("a_changed_generated_column_{case}"),
            &base,
            [&[(changed, args)], &[(new_type, &[])]],
            "column `public.users.score`",
        );
    }
}

// Postgres refuses a generated column that uses another one, whichever comes first.
#[test]
fn a_new_generated_column_that_uses_one_that_becomes_generated_is_refused() {
    let confirm_age: &[&str] = &["--confirm-data-loss", "column", "public.users.age"];
    let confirm_score: &[&str] = &["--confirm-data-loss", "column", "public.users.score"];
    let generated_age = || only(users_with_generated_age);
    let score = || only(users_with_score);
    let cases: [(&str, Branch<'_>, Branch<'_>); 3] = [
        (
            "at_the_end",
            &[(score(), &[])],
            &[(generated_age(), confirm_age)],
        ),
        (
            "score_for_a_time",
            &[(score(), &[]), (only(users), confirm_score)],
            &[(generated_age(), confirm_age)],
        ),
        (
            "generated_age_for_a_time",
            &[(score(), &[])],
            &[(generated_age(), confirm_age), (only(users), &[])],
        ),
    ];
    for (case, ours, theirs) in cases {
        git_branches::assert_refused(
            &format!("a_generated_column_that_uses_a_new_one_{case}"),
            &only(users),
            [ours, theirs],
            &[
                "column `public.users.age`, which becomes generated, and column `public.users.score`",
            ],
        );
    }
}

#[test]
fn a_changed_foreign_key_to_a_column_with_another_type_is_refused() {
    let state = || only(define(users).unique(users.id));
    let without = || state().table(orders);
    let restricted = || state().table(define(orders).foreign_key(orders.user_id, users.id));
    let cascading = || {
        let key = References::to(users.id).on_delete(ReferentialAction::Cascade);
        state().table(define(orders).foreign_key(orders.user_id, key))
    };
    let long_state = || only(define(users_with_long_id).unique(users_with_long_id.id));
    let long_orders = orders_with_long_id;
    let long_without = || long_state().table(long_orders);
    let long_restricted = || {
        let table = define(long_orders);
        long_state().table(table.foreign_key(long_orders.user_id, users_with_long_id.id))
    };

    let cases = [
        ("changed", restricted(), cascading(), long_restricted()),
        ("removed", restricted(), without(), long_restricted()),
        ("new", without(), restricted(), long_without()),
    ];
    for (case, base, changed, new_type) in cases {
        assert_refused(
            &format!("a_changed_foreign_key_{case}"),
            &base,
            [&[(changed, &[])], &[(new_type, &[])]],
            "foreign key `public.orders.orders_user_id_users_id_fkey`",
        );
    }
}

// Postgres does not drop a unique constraint that a foreign key uses.
#[test]
fn a_new_foreign_key_to_a_unique_constraint_that_is_removed_is_refused() {
    let unique = || Schema::new().table(define(users).unique(users.id));
    let new_key = unique().table(define(orders).foreign_key(orders.user_id, users.id));
    assert_refused(
        "a_new_foreign_key_to_a_removed_constraint",
        &unique().table(orders),
        [&[(new_key, &[])], &[(only(users).table(orders), &[])]],
        "foreign key `public.orders.orders_user_id_users_id_fkey`",
    );
}

// Postgres drops them together with the old column, and the branch that adds the column again
// does not know them.
#[test]
fn what_is_new_on_a_column_that_is_created_again_is_refused() {
    let score = || define(users_with_score);
    let column = users_with_score.score;
    let cases = [
        (
            "index",
            only(score().index(Index::on(column).name("by_score"))),
            "index `public.users.by_score`",
        ),
        (
            "unique",
            only(score().unique(column)),
            "unique constraint `public.users.users_score_key`",
        ),
        (
            "primary_key",
            only(users_with_score_in_key),
            "primary key `public.users.users_pkey`",
        ),
        (
            "check",
            only(score().check("positive", gt(column, 0))),
            "check `public.users.positive`",
        ),
    ];
    for (case, new, dropped) in cases {
        assert_refused(
            &format!("new_on_a_recreated_column_{case}"),
            &only(users_with_score),
            [&[(new, &[])], &[(only(users_with_other_score), &[])]],
            dropped,
        );
    }
}

#[test]
fn a_new_check_on_a_removed_column_is_refused() {
    let confirm: &[&str] = &["--confirm-data-loss", "column", "public.users.age"];
    let new_check = only(define(users).check("adult", gt(users.age, 17)));
    git_branches::assert_refused(
        "a_new_check_on_a_removed_column",
        &only(users),
        [&[(new_check, &[])], &[(only(users_without_age), confirm)]],
        &["column `public.users.age`, which is removed or renamed, and check `public.users.adult`"],
    );
}

#[test]
fn a_new_check_on_a_column_of_a_replaced_enum_is_refused() {
    let new_check = only(define(members).check("admin", eq(members.role, Role::Admin)));
    assert_refused(
        "a_new_check_on_a_replaced_enum",
        &only(members),
        [&[(new_check, &[])], &[(only(members_with_one_role), &[])]],
        "check `public.members.admin`",
    );
}

// The migration of the new type can run while the check is there.
#[test]
fn a_check_that_a_branch_adds_and_removes_is_refused() {
    let with_check = only(define(users).check("adult", gt(users.age, 17)));
    assert_refused(
        "a_check_that_a_branch_adds_and_removes",
        &only(users),
        [
            &[(with_check, &[]), (only(users), &[])],
            &[(only(users_with_long_age), &[])],
        ],
        "check `public.users.adult`",
    );
}

// Both run on Postgres, but a schema with both is refused, so nothing in the code fits the merge.
#[test]
fn keys_of_both_branches_on_the_same_columns_are_refused() {
    let unique = |name| only(define(users).unique(UniqueConstraint::on(users.age).name(name)));
    let key = || only(users_with_age_as_key);
    let one = "unique constraint `public.users.one`";
    let two = "unique constraint `public.users.two`";
    let primary = "primary key `public.users.users_pkey`";

    for (test, ours, theirs, conflict) in [
        ("two_unique", unique("one"), unique("two"), [one, two]),
        ("key_and_unique", key(), unique("two"), [primary, two]),
        ("unique_and_key", unique("one"), key(), [one, primary]),
    ] {
        let test = format!("keys_on_the_same_columns_{test}");
        let branches: [Branch<'_>; 2] = [&[(ours, &[])], &[(theirs, &[])]];
        let (folder, _) = two_branches(&test, &only(users), branches);

        let error = folder.run(&only(users), &MERGE).unwrap_err();

        let line = format!("\n- {}, on the same columns\n\n", conflict.join(" and "));
        assert!(error.contains(&line), "{test}: {error}");
    }
}

// Only the ends count: `one` is on another column when the branches meet.
#[tokio::test]
async fn a_unique_constraint_that_moves_away_from_the_same_columns_is_merged() {
    let one_on_age = UniqueConstraint::on(users.age).name("one");
    let one_on_id = || UniqueConstraint::on(users.id).name("one");
    let two = || UniqueConstraint::on(users.age).name("two");
    let ours: Branch<'_> = &[
        (only(define(users).unique(one_on_age)), &[]),
        (only(define(users).unique(one_on_id())), &[]),
    ];
    let theirs: Branch<'_> = &[(only(define(users).unique(two())), &[])];
    let test = "a_unique_constraint_that_moves_away";
    let (folder, names) = two_branches(test, &only(users), [ours, theirs]);

    let both = only(define(users).unique(one_on_id()).unique(two()));
    folder.run(&both, &MERGE).unwrap();

    for order in [[0, 1, 2, 3], [0, 3, 1, 2]] {
        migration::run(&order.map(|migration| folder.sql(&names[migration]))).await;
    }
}

// Postgres keeps them during the change of the type.
#[tokio::test]
async fn changes_that_the_other_branch_does_not_drop_are_merged() {
    let changed = only(
        define(users)
            .check("known", gt(users.id, 0))
            .index(Index::on(users.age).name("by_age"))
            .unique(users.age),
    );
    let both = only(
        define(users_with_long_age)
            .check("known", gt(users_with_long_age.id, 0))
            .index(Index::on(users_with_long_age.age).name("by_age"))
            .unique(users_with_long_age.age),
    );
    assert_merged(
        "changes_that_the_other_branch_does_not_drop",
        &only(users),
        [&[(changed, &[])], &[(only(users_with_long_age), &[])]],
        &both,
    )
    .await;
}

// Each branch writes the check as it was, and neither changed it.
#[tokio::test]
async fn a_check_that_both_branches_create_again_is_merged() {
    let base = only(define(users).check("older", sql!("{} > {}", users.age, users.id)));
    let long_age = only(define(users_with_long_age).check(
        "older",
        sql!("{} > {}", users_with_long_age.age, users_with_long_age.id),
    ));
    let long_id = only(define(users_with_long_id).check(
        "older",
        sql!("{} > {}", users_with_long_id.age, users_with_long_id.id),
    ));
    let both = only(define(users_with_long_columns).check(
        "older",
        sql!(
            "{} > {}",
            users_with_long_columns.age,
            users_with_long_columns.id
        ),
    ));
    assert_merged(
        "a_check_that_both_branches_create_again",
        &base,
        [&[(long_age, &[])], &[(long_id, &[])]],
        &both,
    )
    .await;
}
