//! Indexes and constraints that get a new name, or whose table or column gets one, ported from
//! Drizzle's `drizzle-kit/tests/postgres/pg-constraints.test.ts`. With a new name of the table
//! or the column Postgres keeps the name of the constraint, so the snapshot keeps it too.

mod migration;

use jiff::Timestamp;
use jiff::civil::DateTime;
use migration::{History, migrate_with_renames};
use mizzle::prelude::*;
use mizzle::{
    Index, References, ReferentialAction, Schema, TableDefinition, UniqueConstraint, define,
};
use mizzle_kit::Rename;

#[derive(Table)]
#[table(name = "users")]
struct User {
    name: Option<String>,
}

#[derive(Table)]
#[table(name = "users2")]
struct User2 {
    name2: Option<String>,
}

/// The new names of `users` and `users.name`.
fn renames() -> [Rename; 2] {
    [
        Rename::table("public.users", "users2"),
        Rename::column("public.users2.name", "name2"),
    ]
}

const RENAMED: [&str; 2] = [
    "ALTER TABLE \"users\" RENAME TO \"users2\";",
    "ALTER TABLE \"users2\" RENAME COLUMN \"name\" TO \"name2\";",
];

const NOTHING: [&str; 0] = [];

// drizzle-kit/tests/postgres/pg-constraints.test.ts:259
#[tokio::test]
async fn unique_9() {
    let with_name = |name: &str| define(users).unique(UniqueConstraint::on(users.name).name(name));
    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(with_name("unique_name")),
            &Schema::new().table(with_name("unique_name2")),
            &[Rename::constraint(
                "public.users.unique_name",
                "unique_name2"
            )],
        )
        .await,
        ["ALTER TABLE \"users\" RENAME CONSTRAINT \"unique_name\" TO \"unique_name2\";"]
    );
}

#[derive(Table)]
#[table(name = "users", ident = users_with_email)]
struct UserWithEmail {
    name: Option<String>,
    email: Option<String>,
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:291
#[tokio::test]
async fn unique_10() {
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        name: Option<String>,
        email2: Option<String>,
    }

    let from = define(users_with_email)
        .unique(UniqueConstraint::on(users_with_email.name).name("unique_name"))
        .unique(users_with_email.email);
    let to = define(after)
        .unique(UniqueConstraint::on(after.name).name("unique_name2"))
        .unique(after.email2);
    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(from),
            &Schema::new().table(to),
            &[
                Rename::column("public.users.email", "email2"),
                Rename::constraint("public.users.unique_name", "unique_name2"),
            ],
        )
        .await,
        [
            "ALTER TABLE \"users\" RENAME COLUMN \"email\" TO \"email2\";",
            "ALTER TABLE \"users\" RENAME CONSTRAINT \"unique_name\" TO \"unique_name2\";",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:328
#[tokio::test]
async fn unique_11() {
    let with_names = |of_name: &str, of_email: &str| {
        define(users_with_email)
            .unique(UniqueConstraint::on(users_with_email.name).name(of_name))
            .unique(UniqueConstraint::on(users_with_email.email).name(of_email))
    };
    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(with_names("unique_name", "unique_email")),
            &Schema::new().table(with_names("unique_name2", "unique_email2")),
            &[Rename::constraint(
                "public.users.unique_name",
                "unique_name2"
            )],
        )
        .await,
        [
            "ALTER TABLE \"users\" DROP CONSTRAINT \"unique_email\";",
            "ALTER TABLE \"users\" RENAME CONSTRAINT \"unique_name\" TO \"unique_name2\";",
            "ALTER TABLE \"users\" ADD CONSTRAINT \"unique_email2\" UNIQUE(\"email\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:371
#[tokio::test]
async fn unique_12() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        name: Option<String>,
        email: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "users2", ident = after)]
    struct After {
        name: Option<String>,
        email: Option<String>,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(define(before).unique(before.email)),
            &Schema::new().table(define(after).unique(after.email)),
            &[Rename::table("public.users", "users2")],
        )
        .await,
        ["ALTER TABLE \"users\" RENAME TO \"users2\";"]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:405
#[tokio::test]
async fn unique_13() {
    let mut history = History::start(&Schema::new().table(define(users).unique(users.name)));

    let old_name = UniqueConstraint::on(users2.name2).name("users_name_key");
    let named = Schema::new().table(define(users2).unique(old_name));
    assert_eq!(history.next(&named, &renames()), RENAMED);

    assert_eq!(
        history.next(&Schema::new().table(users2), &[]),
        ["ALTER TABLE \"users2\" DROP CONSTRAINT \"users_name_key\";"]
    );
    history.run().await;
}

/// The first two migrations of the tests `unique_multistep`: the second renames.
fn renamed_unique_constraint() -> History {
    let mut history = History::start(&Schema::new().table(define(users).unique(users.name)));
    let renamed = Schema::new().table(define(users2).unique(users2.name2));
    assert_eq!(history.next(&renamed, &renames()), RENAMED);
    assert_eq!(history.next(&renamed, &[]), NOTHING);
    history
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:464 and :516, which are one form
// here
#[tokio::test]
async fn unique_multistep_1_and_2() {
    let mut history = renamed_unique_constraint();
    assert_eq!(
        history.next(&Schema::new().table(users2), &[]),
        ["ALTER TABLE \"users2\" DROP CONSTRAINT \"users_name_key\";"]
    );
    history.run().await;
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:577
#[tokio::test]
async fn unique_multistep_3() {
    let mut history = renamed_unique_constraint();

    let unique = UniqueConstraint::on(users2.name2).name("name_unique");
    assert_eq!(
        history.next(&Schema::new().table(define(users2).unique(unique)), &[]),
        [
            "ALTER TABLE \"users2\" DROP CONSTRAINT \"users_name_key\";",
            "ALTER TABLE \"users2\" ADD CONSTRAINT \"name_unique\" UNIQUE(\"name2\");",
        ]
    );
    assert_eq!(
        history.next(&Schema::new().table(users2), &[]),
        ["ALTER TABLE \"users2\" DROP CONSTRAINT \"name_unique\";"]
    );
    history.run().await;
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:641
#[tokio::test]
async fn unique_multistep_4() {
    let mut history = renamed_unique_constraint();

    let unique = UniqueConstraint::on(users2.name2).name("name_unique");
    assert_eq!(
        history.next(
            &Schema::new().table(define(users2).unique(unique)),
            &[Rename::constraint(
                "public.users2.users_name_key",
                "name_unique"
            )],
        ),
        ["ALTER TABLE \"users2\" RENAME CONSTRAINT \"users_name_key\" TO \"name_unique\";"]
    );
    assert_eq!(
        history.next(&Schema::new().table(users2), &[]),
        ["ALTER TABLE \"users2\" DROP CONSTRAINT \"name_unique\";"]
    );
    history.run().await;
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2233, a second test of the same name
#[tokio::test]
async fn unique_multistep_3_with_a_name() {
    #[derive(Table)]
    #[table(name = "users2", ident = after)]
    struct After {
        name: Option<String>,
    }

    let before = UniqueConstraint::on(users.name).name("id_uniq");
    let unique = UniqueConstraint::on(after.name).name("id_uniq");
    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(define(users).unique(before)),
            &Schema::new().table(define(after).unique(unique)),
            &[Rename::table("public.users", "users2")],
        )
        .await,
        ["ALTER TABLE \"users\" RENAME TO \"users2\";"]
    );
}

#[derive(Table)]
#[table(name = "table1")]
struct Table1 {
    #[column(primary_key)]
    column1: i32,
    column2: i32,
}

#[derive(Table)]
#[table(name = "table2")]
struct Table2 {
    column1: i32,
    column2: i32,
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:705
#[tokio::test]
async fn unique_multistep_5() {
    let schema = Schema::new()
        .table(define(table1).unique((table1.column1, table1.column2)))
        .table(define(table2).foreign_key(
            (table2.column2, table2.column1),
            (table1.column2, table1.column1),
        ));
    let mut history = History::start(&Schema::new());
    assert_eq!(
        history.next(&schema, &[]),
        [
            "CREATE TABLE \"table1\" (\n\t\"column1\" integer PRIMARY KEY,\n\t\"column2\" integer NOT NULL,\n\tCONSTRAINT \"table1_column1_column2_unique\" UNIQUE(\"column1\",\"column2\")\n);\n",
            "CREATE TABLE \"table2\" (\n\t\"column1\" integer NOT NULL,\n\t\"column2\" integer NOT NULL\n);\n",
            "ALTER TABLE \"table2\" ADD CONSTRAINT \"table2_column2_column1_table1_column2_column1_fkey\" FOREIGN KEY (\"column2\",\"column1\") REFERENCES \"table1\"(\"column2\",\"column1\");",
        ]
    );
    assert_eq!(history.next(&schema, &[]), NOTHING);
    history.run().await;
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:746
#[tokio::test]
async fn unique_index_multistep_1() {
    let index = Index::on((table1.column1, table1.column2)).name("table1_unique");
    let schema = Schema::new()
        .table(define(table1).index(index.unique()))
        .table(define(table2).foreign_key(
            (table2.column1, table2.column2),
            (table1.column1, table1.column2),
        ));
    let mut history = History::start(&Schema::new());
    assert_eq!(
        history.next(&schema, &[]),
        [
            "CREATE TABLE \"table1\" (\n\t\"column1\" integer PRIMARY KEY,\n\t\"column2\" integer NOT NULL\n);\n",
            "CREATE TABLE \"table2\" (\n\t\"column1\" integer NOT NULL,\n\t\"column2\" integer NOT NULL\n);\n",
            "CREATE UNIQUE INDEX \"table1_unique\" ON \"table1\" (\"column1\",\"column2\");",
            "ALTER TABLE \"table2\" ADD CONSTRAINT \"table2_column1_column2_table1_column1_column2_fkey\" FOREIGN KEY (\"column1\",\"column2\") REFERENCES \"table1\"(\"column1\",\"column2\");",
        ]
    );
    assert_eq!(history.next(&schema, &[]), NOTHING);
    history.run().await;
}

/// The first two migrations of the tests `index_multistep`: the second renames.
fn renamed_index() -> History {
    let mut history = History::start(&Schema::new().table(define(users).index(users.name)));
    let renamed = Schema::new().table(define(users2).index(users2.name2));
    assert_eq!(history.next(&renamed, &renames()), RENAMED);
    history
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:786
#[tokio::test]
async fn index_multistep_1() {
    let mut history = renamed_index();
    let same = Schema::new().table(define(users2).index(users2.name2));
    assert_eq!(history.next(&same, &[]), NOTHING);
    assert_eq!(
        history.next(&Schema::new().table(users2), &[]),
        ["DROP INDEX \"users_name_index\";"]
    );
    history.run().await;
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:842 and :971, which are the same
#[tokio::test]
async fn index_multistep_2_and_a_second_3() {
    let mut history = renamed_index();
    let index = Index::on(users2.name2).name("name2_idx");
    assert_eq!(
        history.next(&Schema::new().table(define(users2).index(index)), &[]),
        [
            "DROP INDEX \"users_name_index\";",
            "CREATE INDEX \"name2_idx\" ON \"users2\" (\"name2\");",
        ]
    );
    assert_eq!(
        history.next(&Schema::new().table(users2), &[]),
        ["DROP INDEX \"name2_idx\";"]
    );
    history.run().await;
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:907
#[tokio::test]
async fn index_multistep_3() {
    let mut history = renamed_index();
    let index = Index::on(users2.name2).name("name2_idx");
    assert_eq!(
        history.next(
            &Schema::new().table(define(users2).index(index)),
            &[Rename::index("public.users2.users_name_index", "name2_idx")],
        ),
        ["ALTER INDEX \"users_name_index\" RENAME TO \"name2_idx\";"]
    );
    assert_eq!(
        history.next(&Schema::new().table(users2), &[]),
        ["DROP INDEX \"name2_idx\";"]
    );
    history.run().await;
}

#[derive(Table)]
#[table(name = "users", ident = keyed_users)]
struct KeyedUser {
    #[column(primary_key)]
    name: String,
}

#[derive(Table)]
#[table(name = "users2", ident = keyed_users2)]
struct KeyedUser2 {
    #[column(primary_key)]
    name2: String,
}

/// The first two migrations of the tests `pk_multistep`: the second renames.
fn renamed_primary_key() -> History {
    let mut history = History::start(&Schema::new().table(keyed_users));
    let renamed = Schema::new().table(keyed_users2);
    assert_eq!(history.next(&renamed, &renames()), RENAMED);
    assert_eq!(history.next(&renamed, &[]), NOTHING);
    history
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1173
#[tokio::test]
async fn pk_multistep_1() {
    let mut history = renamed_primary_key();
    assert_eq!(
        history.next(&Schema::new().table(users2), &[]),
        [
            "ALTER TABLE \"users2\" DROP CONSTRAINT \"users_pkey\";",
            "ALTER TABLE \"users2\" ALTER COLUMN \"name2\" DROP NOT NULL;",
        ]
    );
    history.run().await;
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1229
#[tokio::test]
async fn pk_multistep_2() {
    #[derive(Table)]
    #[table(name = "users2", ident = without_key)]
    struct WithoutKey {
        name2: String,
    }

    let mut history = renamed_primary_key();
    let named = define(keyed_users2).primary_key_name("users2_pk");
    assert_eq!(
        history.next(
            &Schema::new().table(named),
            &[Rename::constraint("public.users2.users_pkey", "users2_pk")],
        ),
        ["ALTER TABLE \"users2\" RENAME CONSTRAINT \"users_pkey\" TO \"users2_pk\";"]
    );
    assert_eq!(
        history.next(&Schema::new().table(without_key), &[]),
        ["ALTER TABLE \"users2\" DROP CONSTRAINT \"users2_pk\";"]
    );
    history.run().await;
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1294
#[tokio::test]
async fn pk_multistep_3() {
    let mut history = renamed_primary_key();
    let named = define(keyed_users2).primary_key_name("users2_pk");
    assert_eq!(
        history.next(&Schema::new().table(named), &[]),
        [
            "ALTER TABLE \"users2\" DROP CONSTRAINT \"users_pkey\";",
            "ALTER TABLE \"users2\" ADD CONSTRAINT \"users2_pk\" PRIMARY KEY(\"name2\");",
        ]
    );
    assert_eq!(
        history.next(&Schema::new().table(users2), &[]),
        [
            "ALTER TABLE \"users2\" DROP CONSTRAINT \"users2_pk\";",
            "ALTER TABLE \"users2\" ALTER COLUMN \"name2\" DROP NOT NULL;",
        ]
    );
    history.run().await;
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1366
#[tokio::test]
async fn pk_multistep_4() {
    #[derive(Table)]
    #[table(name = "users2", ident = after)]
    struct After {
        #[column(primary_key)]
        name: String,
    }

    let from = define(keyed_users).primary_key_name("users_pk");
    let to = Schema::new().table(define(after).primary_key_name("users_pk"));
    let mut history = History::start(&Schema::new().table(from));
    assert_eq!(
        history.next(&to, &[Rename::table("public.users", "users2")]),
        ["ALTER TABLE \"users\" RENAME TO \"users2\";"]
    );
    assert_eq!(history.next(&to, &[]), NOTHING);
    history.run().await;
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1412
#[tokio::test]
async fn composite_pk_multistep_1() {
    #[derive(Table)]
    #[table(name = "table1", ident = projects)]
    struct Project {
        #[column(primary_key)]
        dbt_project_id: String,
        #[column(primary_key)]
        id: String,
    }
    #[derive(Table)]
    #[table(name = "table2", ident = project_branches)]
    struct ProjectBranch {
        dbt_project_id: String,
        dbt_branch_id: String,
    }

    let schema = Schema::new()
        .table(projects)
        .table(define(project_branches).foreign_key(
            (
                project_branches.dbt_project_id,
                project_branches.dbt_branch_id,
            ),
            (projects.dbt_project_id, projects.id),
        ));
    let mut history = History::start(&Schema::new());
    assert_eq!(
        history.next(&schema, &[]),
        [
            // The key has the order of the fields, so `id` is not the first column here.
            "CREATE TABLE \"table1\" (\n\t\"dbt_project_id\" text,\n\t\"id\" text,\n\tCONSTRAINT \"table1_pkey\" PRIMARY KEY(\"dbt_project_id\",\"id\")\n);\n",
            "CREATE TABLE \"table2\" (\n\t\"dbt_project_id\" text NOT NULL,\n\t\"dbt_branch_id\" text NOT NULL\n);\n",
            "ALTER TABLE \"table2\" ADD CONSTRAINT \"table2_kbxVCdKFtrgY_fkey\" FOREIGN KEY (\"dbt_project_id\",\"dbt_branch_id\") REFERENCES \"table1\"(\"dbt_project_id\",\"id\");",
        ]
    );
    assert_eq!(history.next(&schema, &[]), NOTHING);
    history.run().await;
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1705
#[tokio::test]
async fn rename_table_with_composite_pk() {
    #[derive(Table)]
    #[table(name = "users", ident = accounts)]
    struct Account {
        #[column(primary_key)]
        id: String,
        full_name: Option<String>,
        email: String,
        phone: Option<String>,
        hashed_password: Option<String>,
        #[column(default = sql!("now()"))]
        updated_at: DateTime,
        #[column(default = sql!("now()"))]
        created_at: DateTime,
    }
    #[derive(Table)]
    #[table(name = "session")]
    struct Session {
        #[column(primary_key)]
        id: String,
        user_id: String,
        expires_at: Timestamp,
    }
    #[derive(Table)]
    #[table(name = "sessions")]
    struct Session2 {
        #[column(primary_key)]
        id: String,
        user_id: String,
        expires_at: Timestamp,
    }
    #[derive(Table)]
    #[table(name = "oauth_account")]
    struct OauthAccount {
        #[column(primary_key)]
        provider_id: String,
        provider_user_id: String,
        #[column(primary_key)]
        user_id: String,
        #[column(default = sql!("now()"))]
        created_at: Timestamp,
    }
    #[derive(Table)]
    #[table(name = "oauth_accounts")]
    struct OauthAccount2 {
        #[column(primary_key)]
        provider_id: String,
        provider_user_id: String,
        #[column(primary_key)]
        user_id: String,
        #[column(default = sql!("now()"))]
        created_at: Timestamp,
    }

    let from = Schema::new()
        .table(define(oauth_account).foreign_key(oauth_account.user_id, accounts.id))
        .table(define(session).foreign_key(session.user_id, accounts.id))
        .table(define(accounts).unique(accounts.email));
    let to = Schema::new()
        .table(define(accounts).unique(accounts.email))
        .table(define(sessions).foreign_key(sessions.user_id, accounts.id))
        .table(define(oauth_accounts).foreign_key(oauth_accounts.user_id, accounts.id));
    let renames = [
        Rename::table("public.oauth_account", "oauth_accounts"),
        Rename::table("public.session", "sessions"),
    ];
    assert_eq!(
        migrate_with_renames(&from, &to, &renames).await,
        [
            "ALTER TABLE \"oauth_account\" RENAME TO \"oauth_accounts\";",
            "ALTER TABLE \"session\" RENAME TO \"sessions\";",
        ]
    );
}

#[derive(Table)]
#[table(name = "users", ident = linked_users)]
struct LinkedUser {
    #[column(primary_key, sql_type = "serial")]
    id: i32,
    id2: Option<i32>,
}

fn linked_table() -> TableDefinition<LinkedUserTable> {
    define(linked_users).foreign_key(linked_users.id2, linked_users.id)
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1945
#[tokio::test]
async fn fk_7() {
    #[derive(Table)]
    #[table(name = "users")]
    struct User {
        #[column(primary_key, sql_type = "serial")]
        id1: i32,
        id2: Option<i32>,
    }

    let from = define(users).foreign_key(users.id2, users.id1);
    let named = References::to(users.id1).name("id2_id1_fk");
    let to = define(users).foreign_key(users.id2, named);
    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(from),
            &Schema::new().table(to),
            &[Rename::constraint(
                "public.users.users_id2_users_id1_fkey",
                "id2_id1_fk"
            )],
        )
        .await,
        ["ALTER TABLE \"users\" RENAME CONSTRAINT \"users_id2_users_id1_fkey\" TO \"id2_id1_fk\";"]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2802
#[tokio::test]
async fn a_foreign_key_rename_on_one_table_keeps_the_change_of_a_foreign_key_with_the_same_name_on_another_table()
 {
    #[derive(Table)]
    #[table(name = "owners")]
    struct Owner {
        #[column(primary_key)]
        id: i32,
    }
    #[derive(Table)]
    #[table(name = "cats")]
    struct Cat {
        #[column(name = "ownerId")]
        owner_id: Option<i32>,
    }
    #[derive(Table)]
    #[table(name = "dogs")]
    struct Dog {
        #[column(name = "ownerId")]
        owner_id: Option<i32>,
    }
    let tables = |name_in_cats: &str, on_delete: ReferentialAction| {
        let of_cats = References::to(owners.id).name(name_in_cats);
        let of_dogs = References::to(owners.id)
            .name("owner_fk")
            .on_delete(on_delete);
        Schema::new()
            .table(owners)
            .table(define(cats).foreign_key(cats.owner_id, of_cats))
            .table(define(dogs).foreign_key(dogs.owner_id, of_dogs))
    };

    assert_eq!(
        migrate_with_renames(
            &tables("owner_fk", ReferentialAction::NoAction),
            &tables("keeper_fk", ReferentialAction::Cascade),
            &[Rename::constraint("public.cats.owner_fk", "keeper_fk")],
        )
        .await,
        [
            "ALTER TABLE \"cats\" RENAME CONSTRAINT \"owner_fk\" TO \"keeper_fk\";",
            "ALTER TABLE \"dogs\" DROP CONSTRAINT \"owner_fk\", ADD CONSTRAINT \"owner_fk\" FOREIGN KEY (\"ownerId\") REFERENCES \"owners\"(\"id\") ON DELETE CASCADE;",
        ]
    );
}

#[derive(Table)]
#[table(name = "users2", ident = linked_users2)]
struct LinkedUser2 {
    #[column(primary_key, sql_type = "serial")]
    id3: i32,
    id2: Option<i32>,
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1918 and :2080
#[tokio::test]
async fn fk_6_and_multistep_1() {
    let mut history = History::start(&Schema::new().table(linked_table()));

    let renames = [
        Rename::table("public.users", "users2"),
        Rename::column("public.users2.id", "id3"),
    ];
    let to = define(linked_users2).foreign_key(linked_users2.id2, linked_users2.id3);
    let to = Schema::new().table(to);
    assert_eq!(
        history.next(&to, &renames),
        [
            "ALTER TABLE \"users\" RENAME TO \"users2\";",
            "ALTER TABLE \"users2\" RENAME COLUMN \"id\" TO \"id3\";",
        ]
    );
    assert_eq!(history.next(&to, &[]), NOTHING);

    assert_eq!(
        history.next(&Schema::new().table(linked_users2), &[]),
        ["ALTER TABLE \"users2\" DROP CONSTRAINT \"users_id2_users_id_fkey\";"]
    );
    history.run().await;
}

#[derive(Table)]
#[table(name = "users2", ident = renamed_users)]
struct RenamedUser {
    #[column(primary_key, sql_type = "serial")]
    id: i32,
    id2: Option<i32>,
}

fn new_table_name() -> [Rename; 1] {
    [Rename::table("public.users", "users2")]
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2026
#[tokio::test]
async fn fk_10() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
    }

    let to = define(renamed_users).foreign_key(renamed_users.id2, renamed_users.id);
    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(before),
            &Schema::new().table(to),
            &new_table_name(),
        )
        .await,
        [
            "ALTER TABLE \"users\" RENAME TO \"users2\";",
            "ALTER TABLE \"users2\" ADD COLUMN \"id2\" integer;",
            "ALTER TABLE \"users2\" ADD CONSTRAINT \"users2_id2_users2_id_fkey\" FOREIGN KEY (\"id2\") REFERENCES \"users2\"(\"id\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2053
#[tokio::test]
async fn fk_11() {
    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(linked_table()),
            &Schema::new().table(renamed_users),
            &new_table_name(),
        )
        .await,
        [
            "ALTER TABLE \"users\" RENAME TO \"users2\";",
            "ALTER TABLE \"users2\" DROP CONSTRAINT \"users_id2_users_id_fkey\";",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2175
#[tokio::test]
async fn fk_multistep_3() {
    let from_key = References::to(linked_users.id).name("users_id2_id1_fkey");
    let to_key = References::to(renamed_users.id).name("users_id2_id1_fkey");
    let from = define(linked_users).foreign_key(linked_users.id2, from_key);
    let to = define(renamed_users).foreign_key(renamed_users.id2, to_key);
    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(from),
            &Schema::new().table(to),
            &new_table_name(),
        )
        .await,
        ["ALTER TABLE \"users\" RENAME TO \"users2\";"]
    );
}

// Drizzle has no test for the four below.

#[tokio::test]
async fn a_foreign_key_stays_when_its_own_column_is_renamed() {
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        parent_id: Option<i32>,
    }

    let to = define(after).foreign_key(after.parent_id, after.id);
    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(linked_table()),
            &Schema::new().table(to),
            &[Rename::column("public.users.id2", "parent_id")],
        )
        .await,
        ["ALTER TABLE \"users\" RENAME COLUMN \"id2\" TO \"parent_id\";"]
    );
}

// The text of the check changes, as in Drizzle, so it is replaced after the rename.
#[tokio::test]
async fn a_check_and_an_index_on_an_expression_are_replaced_when_their_column_is_renamed() {
    let from = define(users)
        .check("name_check", like(users.name, "%_"))
        .index(Index::on(sql!(String, "lower({})", users.name)).name("name_idx"));
    let to = define(users2)
        .check("name_check", like(users2.name2, "%_"))
        .index(Index::on(sql!(String, "lower({})", users2.name2)).name("name_idx"));
    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(from),
            &Schema::new().table(to),
            &renames(),
        )
        .await,
        [
            RENAMED[0],
            RENAMED[1],
            "DROP INDEX \"name_idx\";",
            "CREATE INDEX \"name_idx\" ON \"users2\" (lower(\"name2\"));",
            "ALTER TABLE \"users2\" DROP CONSTRAINT \"name_check\", ADD CONSTRAINT \"name_check\" CHECK (\"name2\" like '%_');",
        ]
    );
}

// The new `users` takes the name of the index, so `users2` cannot keep it.
#[tokio::test]
async fn an_index_gives_its_old_name_to_a_new_table() {
    let mut history = renamed_index();
    let to = Schema::new()
        .table(define(users2).index(users2.name2))
        .table(define(users).index(users.name));
    assert_eq!(
        history.next(&to, &[]),
        [
            "CREATE TABLE \"users\" (\n\t\"name\" text\n);\n",
            "DROP INDEX \"users_name_index\";",
            "CREATE INDEX \"users2_name2_index\" ON \"users2\" (\"name2\");",
            "CREATE INDEX \"users_name_index\" ON \"users\" (\"name\");",
        ]
    );
    history.run().await;
}

// As above, for a constraint: a new column takes the old name of another one.
#[tokio::test]
async fn a_constraint_gives_its_old_name_to_a_new_column() {
    #[derive(Table)]
    #[table(name = "users", ident = with_name2)]
    struct WithName2 {
        name2: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "users", ident = with_both)]
    struct WithBoth {
        name2: Option<String>,
        name: Option<String>,
    }

    let mut history = History::start(&Schema::new().table(define(users).unique(users.name)));
    history.next(
        &Schema::new().table(define(with_name2).unique(with_name2.name2)),
        &[Rename::column("public.users.name", "name2")],
    );
    let both = define(with_both)
        .unique(with_both.name2)
        .unique(with_both.name);
    assert_eq!(
        history.next(&Schema::new().table(both), &[]),
        [
            "ALTER TABLE \"users\" ADD COLUMN \"name\" text;",
            "ALTER TABLE \"users\" ADD CONSTRAINT \"users_name2_key\" UNIQUE(\"name2\");",
            "ALTER TABLE \"users\" DROP CONSTRAINT \"users_name_key\";",
            "ALTER TABLE \"users\" ADD CONSTRAINT \"users_name_key\" UNIQUE(\"name\");",
        ]
    );
    history.run().await;
}
