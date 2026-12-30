//! Renaming tables and moving them to another Postgres schema, ported from Drizzle's
//! `drizzle-kit/tests/postgres/pg-tables.test.ts`. A Postgres schema is known through
//! its tables, so `Other` is there where Drizzle lists an empty one.

mod migration;

use migration::migrate_with_renames;
use mizzle::prelude::*;
use mizzle::{References, Schema, define};
use mizzle_kit::Rename;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: Option<i32>,
}

#[derive(Table)]
#[table(schema = "folder", name = "users", ident = folder_users)]
struct FolderUser {
    id: Option<i32>,
}

#[derive(Table)]
#[table(schema = "folder", name = "other", ident = folder_other)]
struct FolderOther {
    id: Option<i32>,
}

#[derive(Table)]
#[table(schema = "folder2", name = "users", ident = folder2_users)]
struct Folder2User {
    id: Option<i32>,
}

#[derive(Table)]
#[table(schema = "folder2", name = "users2", ident = folder2_users2)]
struct Folder2User2 {
    id: Option<i32>,
}

#[derive(Table)]
#[table(schema = "folder2", name = "other", ident = folder2_other)]
struct Folder2Other {
    id: Option<i32>,
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:195
#[tokio::test]
async fn add_table_7() {
    #[derive(Table)]
    #[table(name = "users1")]
    struct Before {
        id: Option<i32>,
    }
    #[derive(Table)]
    #[table(name = "users2")]
    struct After {
        id: Option<i32>,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(users1),
            &Schema::new().table(users).table(users2),
            &[Rename::table("public.users1", "users2")],
        )
        .await,
        [
            "CREATE TABLE \"users\" (\n\t\"id\" integer\n);\n",
            "ALTER TABLE \"users1\" RENAME TO \"users2\";",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:470
#[tokio::test]
async fn multiproject_schema_alter_table_name_1() {
    #[derive(Table)]
    #[table(name = "prefix_users")]
    struct Before {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
    }
    #[derive(Table)]
    #[table(name = "prefix_users1")]
    struct After {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(prefix_users),
            &Schema::new().table(prefix_users1),
            &[Rename::table("public.prefix_users", "prefix_users1")],
        )
        .await,
        ["ALTER TABLE \"prefix_users\" RENAME TO \"prefix_users1\";"]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:574
#[tokio::test]
async fn change_schema_with_tables_1() {
    let from = Schema::new().table(folder_users);
    let to = Schema::new().table(folder2_users);
    assert_eq!(
        migrate_with_renames(&from, &to, &[Rename::schema("folder", "folder2")]).await,
        ["ALTER SCHEMA \"folder\" RENAME TO \"folder2\";\n"]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:603
#[tokio::test]
async fn change_table_schema_1() {
    let from = Schema::new().table(folder_other).table(users);
    let to = Schema::new().table(folder_other).table(folder_users);
    let renames = [Rename::table("public.users", "folder.users")];
    assert_eq!(
        migrate_with_renames(&from, &to, &renames).await,
        ["ALTER TABLE \"users\" SET SCHEMA \"folder\";\n"]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:633
#[tokio::test]
async fn change_table_schema_2() {
    let from = Schema::new().table(folder_other).table(folder_users);
    let to = Schema::new().table(folder_other).table(users);
    let renames = [Rename::table("folder.users", "public.users")];
    assert_eq!(
        migrate_with_renames(&from, &to, &renames).await,
        ["ALTER TABLE \"folder\".\"users\" SET SCHEMA \"public\";\n"]
    );
}

fn move_to_folder2() -> [Rename; 1] {
    [Rename::table("folder.users", "folder2.users")]
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:663
#[tokio::test]
async fn change_table_schema_3() {
    let others = || Schema::new().table(folder_other).table(folder2_other);
    let from = others().table(folder_users);
    let to = others().table(folder2_users);
    assert_eq!(
        migrate_with_renames(&from, &to, &move_to_folder2()).await,
        ["ALTER TABLE \"folder\".\"users\" SET SCHEMA \"folder2\";\n"]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:696
#[tokio::test]
async fn change_table_schema_4() {
    let from = Schema::new().table(folder_other).table(folder_users);
    let to = Schema::new().table(folder_other).table(folder2_users);
    assert_eq!(
        migrate_with_renames(&from, &to, &move_to_folder2()).await,
        [
            "CREATE SCHEMA \"folder2\";\n",
            "ALTER TABLE \"folder\".\"users\" SET SCHEMA \"folder2\";\n",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:729
#[tokio::test]
async fn change_table_schema_5() {
    let from = Schema::new().table(folder_users);
    let to = Schema::new().table(folder2_users);
    assert_eq!(
        migrate_with_renames(&from, &to, &move_to_folder2()).await,
        [
            "CREATE SCHEMA \"folder2\";\n",
            "ALTER TABLE \"folder\".\"users\" SET SCHEMA \"folder2\";\n",
            "DROP SCHEMA \"folder\";\n",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:762, a second test of the same name
#[tokio::test]
async fn change_table_schema_5_with_a_new_name() {
    let others = || Schema::new().table(folder_other).table(folder2_other);
    let from = others().table(folder_users);
    let to = others().table(folder2_users2);
    let renames = [Rename::table("folder.users", "folder2.users2")];
    assert_eq!(
        migrate_with_renames(&from, &to, &renames).await,
        [
            "ALTER TABLE \"folder\".\"users\" RENAME TO \"users2\";",
            "ALTER TABLE \"folder\".\"users2\" SET SCHEMA \"folder2\";\n",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:792
#[tokio::test]
async fn change_table_schema_6() {
    let from = Schema::new().table(folder_users);
    let to = Schema::new().table(folder2_users2);
    // The table is found by the new name of its schema, in any order of the renames.
    let renames = [
        Rename::table("folder2.users", "users2"),
        Rename::schema("folder", "folder2"),
    ];
    assert_eq!(
        migrate_with_renames(&from, &to, &renames).await,
        [
            "ALTER SCHEMA \"folder\" RENAME TO \"folder2\";\n",
            "ALTER TABLE \"folder2\".\"users\" RENAME TO \"users2\";",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:825
#[tokio::test]
async fn drop_table_and_rename_schema_1() {
    let from = Schema::new().table(folder_other).table(folder_users);
    let to = Schema::new().table(folder2_other);
    assert_eq!(
        migrate_with_renames(&from, &to, &[Rename::schema("folder", "folder2")]).await,
        [
            "ALTER SCHEMA \"folder\" RENAME TO \"folder2\";\n",
            "DROP TABLE \"folder2\".\"users\";",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:1329
#[tokio::test]
async fn rename_table_with_composite_primary_key() {
    #[derive(Table)]
    #[table(name = "table1")]
    struct Before {
        #[column(primary_key)]
        product_id: String,
        #[column(primary_key)]
        category_id: String,
    }
    #[derive(Table)]
    #[table(name = "table2")]
    struct After {
        #[column(primary_key)]
        product_id: String,
        #[column(primary_key)]
        category_id: String,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(table1),
            &Schema::new().table(table2),
            &[Rename::table("public.table1", "table2")],
        )
        .await,
        ["ALTER TABLE \"table1\" RENAME TO \"table2\";"]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:1376
#[tokio::test]
async fn rename_2_tables() {
    #[derive(Table)]
    #[table(name = "table1")]
    struct Table1 {
        #[column(primary_key)]
        id: String,
    }
    #[derive(Table)]
    #[table(name = "table2")]
    struct Table2 {
        #[column(primary_key)]
        id: String,
    }
    #[derive(Table)]
    #[table(name = "table3")]
    struct Table3 {
        #[column(primary_key)]
        id: String,
    }
    #[derive(Table)]
    #[table(name = "table4")]
    struct Table4 {
        #[column(primary_key)]
        id: String,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(table1).table(table2),
            &Schema::new().table(table3).table(table4),
            &[
                Rename::table("public.table1", "table3"),
                Rename::table("public.table2", "table4"),
            ],
        )
        .await,
        [
            "ALTER TABLE \"table1\" RENAME TO \"table3\";",
            "ALTER TABLE \"table2\" RENAME TO \"table4\";",
        ]
    );
}

#[derive(Table)]
#[table(name = "owners")]
struct Owner {
    #[column(primary_key)]
    id: i32,
}

#[derive(Table)]
#[table(name = "pets")]
struct Pet {
    owner_id: Option<i32>,
}

#[derive(Table)]
#[table(schema = "folder", name = "pets", ident = folder_pets)]
struct FolderPet {
    owner_id: Option<i32>,
}

fn pets_with_owner() -> Schema {
    let key = References::to(owners.id).name("owner_fk");
    Schema::new()
        .table(folder_other)
        .table(owners)
        .table(define(pets).foreign_key(pets.owner_id, key))
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:1706, without its cases of row level
// security
#[tokio::test]
async fn a_table_move_together_with_a_drop_of_its_foreign_key_writes_sql_that_runs() {
    let to = Schema::new()
        .table(folder_other)
        .table(owners)
        .table(folder_pets);
    let renames = [Rename::table("public.pets", "folder.pets")];
    assert_eq!(
        migrate_with_renames(&pets_with_owner(), &to, &renames).await,
        [
            "ALTER TABLE \"pets\" SET SCHEMA \"folder\";\n",
            "ALTER TABLE \"folder\".\"pets\" DROP CONSTRAINT \"owner_fk\";",
        ]
    );
}

// Drizzle drops `owners` first, which Postgres refuses.
#[tokio::test]
async fn a_table_moves_while_the_table_that_it_references_is_dropped() {
    let to = Schema::new().table(folder_other).table(folder_pets);
    let renames = [Rename::table("public.pets", "folder.pets")];
    assert_eq!(
        migrate_with_renames(&pets_with_owner(), &to, &renames).await,
        [
            "ALTER TABLE \"pets\" DROP CONSTRAINT \"owner_fk\";",
            "DROP TABLE \"owners\";",
            "ALTER TABLE \"pets\" SET SCHEMA \"folder\";\n",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:1758
#[tokio::test]
async fn a_table_moves_where_a_dropped_table_holds_the_name_of_its_primary_key() {
    #[derive(Table)]
    #[table(schema = "folder", name = "users_old")]
    struct OldUser {
        #[column(primary_key)]
        id: i32,
    }
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        #[column(primary_key)]
        id: i32,
    }
    #[derive(Table)]
    #[table(schema = "folder", name = "users", ident = after)]
    struct After {
        #[column(primary_key)]
        id: i32,
    }

    let from = Schema::new()
        .table(define(users_old).primary_key_name("users_pkey"))
        .table(before);
    let to = Schema::new().table(after);
    let renames = [Rename::table("public.users", "folder.users")];
    assert_eq!(
        migrate_with_renames(&from, &to, &renames).await,
        [
            "DROP TABLE \"folder\".\"users_old\";",
            "ALTER TABLE \"users\" SET SCHEMA \"folder\";\n",
        ]
    );
}

#[derive(Table)]
#[table(name = "users", ident = named_users)]
struct NamedUser {
    #[column(primary_key)]
    id: i32,
    name: Option<String>,
}

#[derive(Table)]
#[table(schema = "folder", name = "users", ident = folder_named_users)]
struct FolderNamedUser {
    #[column(primary_key)]
    id: i32,
    name: Option<String>,
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:1776
#[tokio::test]
async fn drop_column_in_a_renamed_table() {
    #[derive(Table)]
    #[table(name = "accounts")]
    struct Account {
        #[column(primary_key)]
        id: i32,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(named_users),
            &Schema::new().table(accounts),
            &[Rename::table("public.users", "accounts")],
        )
        .await,
        [
            "ALTER TABLE \"users\" RENAME TO \"accounts\";",
            "ALTER TABLE \"accounts\" DROP COLUMN \"name\";",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:1802
#[tokio::test]
async fn drop_column_in_a_table_that_moves_to_another_schema() {
    #[derive(Table)]
    #[table(schema = "folder", name = "users", ident = after)]
    struct After {
        #[column(primary_key)]
        id: i32,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(folder_other).table(named_users),
            &Schema::new().table(folder_other).table(after),
            &[Rename::table("public.users", "folder.users")],
        )
        .await,
        [
            "ALTER TABLE \"users\" SET SCHEMA \"folder\";\n",
            "ALTER TABLE \"folder\".\"users\" DROP COLUMN \"name\";",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:1831
#[tokio::test]
async fn drop_column_in_a_table_in_a_renamed_schema() {
    #[derive(Table)]
    #[table(schema = "folder2", name = "users", ident = after)]
    struct After {
        #[column(primary_key)]
        id: i32,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(folder_named_users),
            &Schema::new().table(after),
            &[Rename::schema("folder", "folder2")],
        )
        .await,
        [
            "ALTER SCHEMA \"folder\" RENAME TO \"folder2\";\n",
            "ALTER TABLE \"folder2\".\"users\" DROP COLUMN \"name\";",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:1857
#[tokio::test]
async fn drop_column_in_a_table_that_is_renamed_and_moves_to_another_schema() {
    #[derive(Table)]
    #[table(schema = "folder", name = "accounts")]
    struct Account {
        #[column(primary_key)]
        id: i32,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(folder_other).table(named_users),
            &Schema::new().table(folder_other).table(accounts),
            &[Rename::table("public.users", "folder.accounts")],
        )
        .await,
        [
            "ALTER TABLE \"users\" RENAME TO \"accounts\";",
            "ALTER TABLE \"accounts\" SET SCHEMA \"folder\";\n",
            "ALTER TABLE \"folder\".\"accounts\" DROP COLUMN \"name\";",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:1887
#[tokio::test]
async fn drop_column_in_a_renamed_table_in_a_renamed_schema() {
    #[derive(Table)]
    #[table(schema = "folder2", name = "accounts")]
    struct Account {
        #[column(primary_key)]
        id: i32,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(folder_named_users),
            &Schema::new().table(accounts),
            &[
                Rename::schema("folder", "folder2"),
                Rename::table("folder2.users", "accounts"),
            ],
        )
        .await,
        [
            "ALTER SCHEMA \"folder\" RENAME TO \"folder2\";\n",
            "ALTER TABLE \"folder2\".\"users\" RENAME TO \"accounts\";",
            "ALTER TABLE \"folder2\".\"accounts\" DROP COLUMN \"name\";",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:1921
#[tokio::test]
async fn drop_primary_key_in_a_renamed_table() {
    #[derive(Table)]
    #[table(name = "accounts")]
    struct Account {
        id: i32,
        name: Option<String>,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(named_users),
            &Schema::new().table(accounts),
            &[Rename::table("public.users", "accounts")],
        )
        .await,
        [
            "ALTER TABLE \"users\" RENAME TO \"accounts\";",
            "ALTER TABLE \"accounts\" DROP CONSTRAINT \"users_pkey\";",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:1555
#[tokio::test]
async fn rename_table_with_identity_column() {
    #[derive(Table)]
    #[table(name = "hello")]
    struct Hello {
        #[column(primary_key, generated_always_as_identity)]
        id: i32,
    }
    #[derive(Table)]
    #[table(name = "hello2")]
    struct Hello2 {
        #[column(primary_key, generated_always_as_identity)]
        id: i32,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(hello),
            &Schema::new().table(hello2),
            &[Rename::table("public.hello", "hello2")]
        )
        .await,
        ["ALTER TABLE \"hello\" RENAME TO \"hello2\";"]
    );
}
