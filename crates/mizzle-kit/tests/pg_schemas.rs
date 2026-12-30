//! Creating, renaming and removing Postgres schemas, ported from Drizzle's
//! `drizzle-kit/tests/postgres/pg-schemas.test.ts`. A schema is known through its
//! tables, so each has one here.

mod migration;

use migration::{create, migrate, migrate_with_renames};
use mizzle::Schema;
use mizzle::prelude::*;
use mizzle_kit::Rename;

#[derive(Table)]
#[table(schema = "dev", name = "users", ident = dev_users)]
struct DevUser {
    id: Option<i32>,
}

#[derive(Table)]
#[table(schema = "dev2", name = "users", ident = dev2_users)]
struct Dev2User {
    id: Option<i32>,
}

// drizzle-kit/tests/postgres/pg-schemas.test.ts:22
#[tokio::test]
async fn add_schema_1() {
    assert_eq!(
        create(&Schema::new().table(dev_users)).await,
        [
            "CREATE SCHEMA \"dev\";\n",
            "CREATE TABLE \"dev\".\"users\" (\n\t\"id\" integer\n);\n",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-schemas.test.ts:41
#[tokio::test]
async fn add_schema_2() {
    let from = Schema::new().table(dev_users);
    let to = Schema::new().table(dev_users).table(dev2_users);
    assert_eq!(
        migrate(&from, &to).await,
        [
            "CREATE SCHEMA \"dev2\";\n",
            "CREATE TABLE \"dev2\".\"users\" (\n\t\"id\" integer\n);\n",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-schemas.test.ts:65
#[tokio::test]
async fn delete_schema_1() {
    assert_eq!(
        migrate(&Schema::new().table(dev_users), &Schema::new()).await,
        ["DROP TABLE \"dev\".\"users\";", "DROP SCHEMA \"dev\";\n"]
    );
}

// drizzle-kit/tests/postgres/pg-schemas.test.ts:85
#[tokio::test]
async fn delete_schema_2() {
    let from = Schema::new().table(dev_users).table(dev2_users);
    let to = Schema::new().table(dev_users);
    assert_eq!(
        migrate(&from, &to).await,
        ["DROP TABLE \"dev2\".\"users\";", "DROP SCHEMA \"dev2\";\n"]
    );
}

// drizzle-kit/tests/postgres/pg-schemas.test.ts:109
#[tokio::test]
async fn rename_schema_1() {
    let from = Schema::new().table(dev_users);
    let to = Schema::new().table(dev2_users);
    assert_eq!(
        migrate_with_renames(&from, &to, &[Rename::schema("dev", "dev2")]).await,
        ["ALTER SCHEMA \"dev\" RENAME TO \"dev2\";\n"]
    );
}

// drizzle-kit/tests/postgres/pg-schemas.test.ts:135
#[tokio::test]
async fn rename_schema_2() {
    #[derive(Table)]
    #[table(schema = "dev1", name = "users", ident = dev1_users)]
    struct Dev1User {
        id: Option<i32>,
    }

    let from = Schema::new().table(dev_users).table(dev1_users);
    let to = Schema::new().table(dev_users).table(dev2_users);
    assert_eq!(
        migrate_with_renames(&from, &to, &[Rename::schema("dev1", "dev2")]).await,
        ["ALTER SCHEMA \"dev1\" RENAME TO \"dev2\";\n"]
    );
}
