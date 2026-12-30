//! `--rename constraint` and `--rename index` together with other changes of the same table,
//! which Drizzle has no tests for. Its own cases are in `pg_constraints_renamed.rs` and
//! `pg_checks.rs`.

#![expect(
    dead_code,
    reason = "nothing reads the rows of a table here, only its columns are used"
)]

mod git_branches;
mod migration;
mod migrations_folder;

use git_branches::{assert_merged, assert_refused};
use migration::{History, migrate_with_renames};
use migrations_folder::Folder;
use mizzle::prelude::*;
use mizzle::{
    Index, IntoSchemaTable, References, ReferentialAction, Schema, UniqueConstraint, define,
};
use mizzle_kit::Rename;
use serde_json::json;

#[derive(Table)]
#[table(name = "users")]
struct User {
    #[column(primary_key)]
    id: i32,
    age: i32,
    email: String,
}

/// `users` where `id` and `age` have another type.
#[derive(Table)]
#[table(name = "users", ident = users_with_long_columns)]
struct UserWithLongColumns {
    #[column(primary_key)]
    id: i64,
    age: i64,
    email: String,
}

#[derive(Table)]
#[table(name = "users", ident = users_without_age)]
struct UserWithoutAge {
    #[column(primary_key)]
    id: i32,
    email: String,
}

/// `users` with a new name.
#[derive(Table)]
#[table(name = "accounts")]
struct Account {
    #[column(primary_key)]
    id: i32,
    age: i32,
    email: String,
}

/// `users` with a new name in another Postgres schema.
#[derive(Table)]
#[table(schema = "crm", name = "accounts", ident = crm_accounts)]
struct CrmAccount {
    #[column(primary_key)]
    id: i32,
    age: i32,
    email: String,
}

#[derive(Table)]
#[table(name = "posts")]
struct Post {
    author_id: i32,
}

#[derive(Table)]
#[table(name = "posts", ident = posts_with_long_id)]
struct PostWithLongId {
    author_id: i64,
}

fn one(table: impl IntoSchemaTable) -> Schema {
    Schema::new().table(table)
}

// The way out when a new `users` needs the names that `accounts` still has.
#[tokio::test]
async fn a_renamed_table_can_get_the_default_names_later() {
    let mut history = History::start(&one(define(users).unique(users.email).index(users.age)));
    let renamed = one(define(accounts).unique(accounts.email).index(accounts.age));
    history.next(&renamed, &[Rename::table("public.users", "accounts")]);

    assert_eq!(
        history.next(
            &renamed,
            &[
                Rename::constraint("public.accounts.users_pkey", "accounts_pkey"),
                Rename::constraint("public.accounts.users_email_key", "accounts_email_key"),
                Rename::index("public.accounts.users_age_index", "accounts_age_index"),
            ],
        ),
        [
            "ALTER INDEX \"users_age_index\" RENAME TO \"accounts_age_index\";",
            "ALTER TABLE \"accounts\" RENAME CONSTRAINT \"users_email_key\" TO \"accounts_email_key\";",
            "ALTER TABLE \"accounts\" RENAME CONSTRAINT \"users_pkey\" TO \"accounts_pkey\";",
        ]
    );

    // `users_pkey` is free now.
    let both = renamed.table(define(users).unique(users.email).index(users.age));
    history.next(&both, &[]);
    history.run().await;
}

#[tokio::test]
async fn a_foreign_key_stays_when_the_key_that_it_references_is_renamed() {
    let schema = |key: &str| {
        Schema::new()
            .table(define(users).primary_key_name(key))
            .table(define(posts).foreign_key(posts.author_id, users.id))
    };

    assert_eq!(
        migrate_with_renames(
            &schema("old_pk"),
            &schema("new_pk"),
            &[Rename::constraint("public.users.old_pk", "new_pk")],
        )
        .await,
        ["ALTER TABLE \"users\" RENAME CONSTRAINT \"old_pk\" TO \"new_pk\";"]
    );
}

#[tokio::test]
async fn what_changes_too_is_renamed_first() {
    let from = Schema::new()
        .table(
            define(users)
                .unique(UniqueConstraint::on(users.email).name("old_unique"))
                .index(Index::on(users.age).name("old_index"))
                .check("old_check", gt(users.age, 0)),
        )
        .table(define(posts).foreign_key(
            posts.author_id,
            References::to(users.id).name("old_foreign_key"),
        ));
    let to = Schema::new()
        .table(
            define(users)
                .unique(UniqueConstraint::on((users.email, users.age)).name("new_unique"))
                .index(Index::on(users.age).name("new_index").unique())
                .check("new_check", gt(users.age, 5)),
        )
        .table(
            define(posts).foreign_key(
                posts.author_id,
                References::to(users.id)
                    .name("new_foreign_key")
                    .on_delete(ReferentialAction::Cascade),
            ),
        );

    assert_eq!(
        migrate_with_renames(
            &from,
            &to,
            &[
                Rename::constraint("public.users.old_unique", "new_unique"),
                Rename::index("public.users.old_index", "new_index"),
                Rename::constraint("public.users.old_check", "new_check"),
                Rename::constraint("public.posts.old_foreign_key", "new_foreign_key"),
            ],
        )
        .await,
        [
            "ALTER TABLE \"posts\" RENAME CONSTRAINT \"old_foreign_key\" TO \"new_foreign_key\";",
            "ALTER TABLE \"users\" RENAME CONSTRAINT \"old_check\" TO \"new_check\";",
            "ALTER INDEX \"old_index\" RENAME TO \"new_index\";",
            "ALTER TABLE \"users\" RENAME CONSTRAINT \"old_unique\" TO \"new_unique\";",
            "DROP INDEX \"new_index\";",
            "CREATE UNIQUE INDEX \"new_index\" ON \"users\" (\"age\");",
            "ALTER TABLE \"users\" DROP CONSTRAINT \"new_unique\";",
            "ALTER TABLE \"users\" ADD CONSTRAINT \"new_unique\" UNIQUE(\"email\",\"age\");",
            "ALTER TABLE \"posts\" DROP CONSTRAINT \"new_foreign_key\", ADD CONSTRAINT \"new_foreign_key\" FOREIGN KEY (\"author_id\") REFERENCES \"users\"(\"id\") ON DELETE CASCADE;",
            "ALTER TABLE \"users\" DROP CONSTRAINT \"new_check\", ADD CONSTRAINT \"new_check\" CHECK (\"age\" > 5);",
        ]
    );
}

// A new type of a column drops the check, the partial index and the foreign key that use it,
// under their new names.
#[tokio::test]
async fn what_is_in_the_way_of_a_new_type_is_renamed_before_it_is_dropped() {
    let from = Schema::new()
        .table(
            define(users)
                .index(
                    Index::on(users.email)
                        .name("old_index")
                        .where_(gt(users.age, 0)),
                )
                .check("old_check", gt(users.age, 0)),
        )
        .table(define(posts).foreign_key(
            posts.author_id,
            References::to(users.id).name("old_foreign_key"),
        ));
    let after = users_with_long_columns;
    let to = Schema::new()
        .table(
            define(after)
                .index(
                    Index::on(after.email)
                        .name("new_index")
                        .where_(gt(after.age, 0)),
                )
                .check("new_check", gt(after.age, 0)),
        )
        .table(define(posts_with_long_id).foreign_key(
            posts_with_long_id.author_id,
            References::to(after.id).name("new_foreign_key"),
        ));

    assert_eq!(
        migrate_with_renames(
            &from,
            &to,
            &[
                Rename::index("public.users.old_index", "new_index"),
                Rename::constraint("public.users.old_check", "new_check"),
                Rename::constraint("public.posts.old_foreign_key", "new_foreign_key"),
            ],
        )
        .await,
        [
            "ALTER TABLE \"posts\" RENAME CONSTRAINT \"old_foreign_key\" TO \"new_foreign_key\";",
            "ALTER TABLE \"posts\" DROP CONSTRAINT \"new_foreign_key\";",
            "ALTER TABLE \"users\" RENAME CONSTRAINT \"old_check\" TO \"new_check\";",
            "ALTER TABLE \"users\" DROP CONSTRAINT \"new_check\";",
            "ALTER INDEX \"old_index\" RENAME TO \"new_index\";",
            "DROP INDEX \"new_index\";",
            "ALTER TABLE \"users\" ALTER COLUMN \"id\" SET DATA TYPE bigint USING \"id\"::bigint;",
            "ALTER TABLE \"users\" ALTER COLUMN \"age\" SET DATA TYPE bigint USING \"age\"::bigint;",
            "ALTER TABLE \"posts\" ALTER COLUMN \"author_id\" SET DATA TYPE bigint USING \"author_id\"::bigint;",
            "CREATE INDEX \"new_index\" ON \"users\" (\"email\") WHERE \"age\" > 0;",
            "ALTER TABLE \"posts\" ADD CONSTRAINT \"new_foreign_key\" FOREIGN KEY (\"author_id\") REFERENCES \"users\"(\"id\");",
            "ALTER TABLE \"users\" ADD CONSTRAINT \"new_check\" CHECK (\"age\" > 0);",
        ]
    );
}

// Postgres drops the constraint with the column, so there is nothing to rename after that.
#[tokio::test]
async fn a_constraint_that_loses_a_column_is_renamed_before_the_column_is_dropped() {
    let from =
        define(users).unique(UniqueConstraint::on((users.email, users.age)).name("old_unique"));
    let after = users_without_age;
    let to = define(after).unique(UniqueConstraint::on(after.email).name("new_unique"));

    assert_eq!(
        migrate_with_renames(
            &one(from),
            &one(to),
            &[Rename::constraint("public.users.old_unique", "new_unique")],
        )
        .await,
        [
            "ALTER TABLE \"users\" RENAME CONSTRAINT \"old_unique\" TO \"new_unique\";",
            "ALTER TABLE \"users\" DROP COLUMN \"age\";",
            "ALTER TABLE \"users\" ADD CONSTRAINT \"new_unique\" UNIQUE(\"email\");",
        ]
    );
}

// The same for a key with a generated column, which is dropped earlier than a plain one.
#[tokio::test]
async fn a_key_with_a_generated_column_is_renamed_before_the_column_is_created_again() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        #[column(primary_key)]
        id: i32,
        #[column(primary_key, generated = sql!("{} * 2", before.id))]
        score: i32,
    }
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        #[column(primary_key)]
        id: i32,
        #[column(primary_key, generated = sql!("{} * 3", after.id))]
        score: i32,
    }

    assert_eq!(
        migrate_with_renames(
            &one(define(before).primary_key_name("old_pk")),
            &one(define(after).primary_key_name("new_pk")),
            &[Rename::constraint("public.users.old_pk", "new_pk")],
        )
        .await,
        [
            "ALTER TABLE \"users\" RENAME CONSTRAINT \"old_pk\" TO \"new_pk\";",
            "ALTER TABLE \"users\" DROP COLUMN \"score\";",
            "ALTER TABLE \"users\" ADD COLUMN \"score\" integer GENERATED ALWAYS AS (\"users\".\"id\" * 3) STORED;",
            "ALTER TABLE \"users\" ADD CONSTRAINT \"new_pk\" PRIMARY KEY(\"id\",\"score\");",
        ]
    );
}

// The foreign key is renamed while its table still has the old schema.
#[tokio::test]
async fn the_constraints_of_a_table_that_moves_are_renamed() {
    let from = define(users)
        .foreign_key(users.age, References::to(users.id).name("old_foreign_key"))
        .index(Index::on(users.age).name("old_index"))
        .check("old_check", gt(users.age, 0));
    let after = crm_accounts;
    let to = define(after)
        .foreign_key(after.age, References::to(after.id).name("new_foreign_key"))
        .index(Index::on(after.age).name("new_index"))
        .check("new_check", gt(after.age, 0));

    assert_eq!(
        migrate_with_renames(
            &one(from),
            &one(to),
            &[
                Rename::table("public.users", "crm.accounts"),
                Rename::constraint("crm.accounts.users_pkey", "accounts_pkey"),
                Rename::constraint("crm.accounts.old_foreign_key", "new_foreign_key"),
                Rename::constraint("crm.accounts.old_check", "new_check"),
                Rename::index("crm.accounts.old_index", "new_index"),
            ],
        )
        .await,
        [
            "CREATE SCHEMA \"crm\";\n",
            "ALTER TABLE \"users\" RENAME TO \"accounts\";",
            "ALTER TABLE \"accounts\" RENAME CONSTRAINT \"old_foreign_key\" TO \"new_foreign_key\";",
            "ALTER TABLE \"accounts\" SET SCHEMA \"crm\";\n",
            "ALTER TABLE \"crm\".\"accounts\" RENAME CONSTRAINT \"old_check\" TO \"new_check\";",
            "ALTER INDEX \"crm\".\"old_index\" RENAME TO \"new_index\";",
            "ALTER TABLE \"crm\".\"accounts\" RENAME CONSTRAINT \"users_pkey\" TO \"accounts_pkey\";",
        ]
    );
}

// An index and the index of a unique constraint cannot have one name in a Postgres schema.
#[tokio::test]
async fn a_constraint_can_take_the_name_of_an_index_that_is_dropped() {
    let from = Schema::new()
        .table(define(users).unique(UniqueConstraint::on(users.email).name("old_unique")))
        .table(define(posts).index(Index::on(posts.author_id).name("wanted")));
    let to = Schema::new()
        .table(define(users).unique(UniqueConstraint::on(users.email).name("wanted")))
        .table(posts);

    assert_eq!(
        migrate_with_renames(
            &from,
            &to,
            &[Rename::constraint("public.users.old_unique", "wanted")],
        )
        .await,
        [
            "DROP INDEX \"wanted\";",
            "ALTER TABLE \"users\" RENAME CONSTRAINT \"old_unique\" TO \"wanted\";",
        ]
    );
}

// The file has `public.users.email->public.users.mail` for both, and does not say what it is.
#[tokio::test]
async fn a_constraint_with_the_name_of_a_renamed_column_is_renamed_with_it() {
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        #[column(primary_key)]
        id: i32,
        age: i32,
        mail: String,
    }

    let from = define(users).unique(UniqueConstraint::on(users.email).name("email"));
    let to = define(after).unique(UniqueConstraint::on(after.mail).name("mail"));
    assert_eq!(
        migrate_with_renames(
            &one(from),
            &one(to),
            &[Rename::column("public.users.email", "mail")],
        )
        .await,
        [
            "ALTER TABLE \"users\" RENAME COLUMN \"email\" TO \"mail\";",
            "ALTER TABLE \"users\" RENAME CONSTRAINT \"email\" TO \"mail\";",
        ]
    );
}

// The other way round it would mix two columns, so it is refused.
#[test]
fn a_rename_that_would_also_rename_a_column_is_an_error() {
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        #[column(primary_key)]
        id: i32,
        age: i32,
        mail: String,
    }

    let cases = [
        (
            "constraint",
            one(define(users).unique(UniqueConstraint::on(users.email).name("email"))),
            one(define(after).unique(UniqueConstraint::on(after.mail).name("mail"))),
        ),
        (
            "index",
            one(define(users).index(Index::on(users.email).name("email"))),
            one(define(after).index(Index::on(after.mail).name("mail"))),
        ),
    ];
    for (kind, from, to) in cases {
        let folder = Folder::new(&format!("a_rename_of_a_column_and_of_its_{kind}"));
        let first = folder.generate(&from, "create_users");
        let rename = ["--rename", kind, "public.users.email", "mail"];
        let args = [&["generate", "--name", "next"][..], &rename].concat();

        assert_eq!(
            folder.run(&to, &args),
            Err(
                "cannot rename `public.users.email` to `public.users.mail` without the column \
                 that has the same names: the snapshot does not say what a rename belongs to, so \
                 the column would be renamed too. Rename the column as well, or leave this rename \
                 out, and the constraint or the index is created again"
                    .to_owned()
            )
        );
        assert_eq!(folder.migrations(), [first]);

        let with_column = ["--rename", "column", "public.users.email", "mail"];
        folder
            .run(&to, &[&args[..], &with_column].concat())
            .unwrap();
        assert!(
            folder
                .sql(&folder.newest())
                .starts_with("ALTER TABLE \"users\" RENAME COLUMN \"email\" TO \"mail\";")
        );
    }
}

fn with_unique_constraint(name: &str) -> Schema {
    one(define(users).unique(UniqueConstraint::on(users.email).name(name)))
}

const RENAME_UNIQUE: [&str; 4] = [
    "--rename",
    "constraint",
    "public.users.old_unique",
    "new_unique",
];

#[test]
fn generate_writes_the_rename_to_the_snapshot() {
    let folder = Folder::new("generate_writes_the_rename_of_a_constraint");
    folder.generate(&with_unique_constraint("old_unique"), "create_users");
    let to = with_unique_constraint("new_unique");

    let args = [&["generate", "--name", "next"][..], &RENAME_UNIQUE].concat();
    folder.run(&to, &args).unwrap();

    let second = folder.newest();
    assert_eq!(
        folder.sql(&second),
        "ALTER TABLE \"users\" RENAME CONSTRAINT \"old_unique\" TO \"new_unique\";"
    );
    assert_eq!(
        folder.snapshot(&second)["renames"],
        json!(["public.users.old_unique->public.users.new_unique"])
    );
    folder.run(&to, &["check"]).unwrap();
}

#[test]
fn a_rename_that_does_not_fit_is_an_error() {
    let folder = Folder::new("a_rename_of_a_constraint_that_does_not_fit");
    let from = define(users)
        .unique(UniqueConstraint::on(users.email).name("old_unique"))
        .index(Index::on(users.age).name("old_index"));
    let first = folder.generate(&one(from), "create_users");
    let to = one(define(users)
        .check("new_check", gt(users.age, 0))
        .index(Index::on(users.age).name("old_index")))
    .table(define(posts).unique(UniqueConstraint::on(posts.author_id).name("of_posts")));

    let cases = [
        (
            ["constraint", "old_unique", "new_check"],
            "cannot rename constraint `old_unique`: the last migration has no such constraint. \
             Write `schema.table.constraint`, with the new names of a renamed schema and a \
             renamed table",
        ),
        (
            ["index", "public.users.old_unique", "new_check"],
            "cannot rename index `public.users.old_unique`: the last migration has no such \
             index. Write `schema.table.index`, with the new names of a renamed schema and a \
             renamed table",
        ),
        (
            ["index", "public.users.old_index", "new_index"],
            "cannot rename index `public.users.old_index`: the schema in the code still has it",
        ),
        // A unique constraint cannot become a check.
        (
            ["constraint", "public.users.old_unique", "new_check"],
            "cannot rename constraint `public.users.old_unique` to `new_check`: the schema in \
             the code has no new constraint of this name",
        ),
        // It cannot move to another table.
        (
            ["constraint", "public.users.old_unique", "of_posts"],
            "cannot rename constraint `public.users.old_unique` to `of_posts`: the schema in \
             the code has no new constraint of this name",
        ),
    ];
    for (rename, expected) in cases {
        let args = [&["generate", "--name", "next", "--rename"][..], &rename].concat();
        assert_eq!(folder.run(&to, &args), Err(expected.to_owned()));
    }
    assert_eq!(folder.migrations(), [first]);
}

#[test]
fn a_merge_refuses_a_renamed_constraint_that_the_other_branch_drops() {
    let from = one(define(users).check("old_check", gt(users.age, 0)));
    let renamed = one(define(users).check("new_check", gt(users.age, 0)));
    let after = users_with_long_columns;
    let converted = one(define(after).check("old_check", gt(after.age, 0)));
    let changed = one(define(users).check("old_check", gt(users.age, 5)));
    let rename = [
        "--rename",
        "constraint",
        "public.users.old_check",
        "new_check",
    ];

    assert_refused(
        "a_merge_refuses_a_renamed_check_of_a_converted_column",
        &from,
        [&[(renamed.clone(), &rename)], &[(converted, &[])]],
        &[
            "check `public.users.new_check`, which the other branch has to drop",
            "check `public.users.old_check`, which the other branch has to drop",
        ],
    );
    assert_refused(
        "a_merge_refuses_a_renamed_check_that_changed",
        &from,
        [&[(renamed, &rename)], &[(changed, &[])]],
        &["check `public.users.old_check`, which both branches changed"],
    );
}

// It was refused when the rename dropped the constraint that the new foreign key needs.
#[tokio::test]
async fn a_merge_accepts_a_renamed_constraint_and_a_new_foreign_key_to_its_column() {
    let schema = |unique: &str, reference: bool| {
        let unique = UniqueConstraint::on(users.age).name(unique);
        let mut table = define(posts);
        if reference {
            table = table.foreign_key(posts.author_id, users.age);
        }
        Schema::new()
            .table(define(users).unique(unique))
            .table(table)
    };

    assert_merged(
        "a_merge_accepts_a_renamed_constraint_and_a_new_foreign_key",
        &schema("old_unique", false),
        [
            &[(schema("new_unique", false), &RENAME_UNIQUE)],
            &[(schema("old_unique", true), &[])],
        ],
        &schema("new_unique", true),
    )
    .await;
}
