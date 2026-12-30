//! Renaming enums and moving them to another Postgres schema, ported from Drizzle's
//! `drizzle-kit/tests/postgres/pg-enums.test.ts`. Drizzle lists an enum on its own. Here it
//! follows from a column that uses it, and `Keep1` and `Keep2` keep the Postgres schemas
//! that Drizzle lists on their own.

mod migration;

use migration::migrate_with_renames;
use mizzle::Schema;
use mizzle::prelude::*;
use mizzle_kit::Rename;

#[derive(Table)]
#[table(schema = "folder1", name = "keep", ident = keep1)]
struct Keep1 {
    id: i32,
}

#[derive(Table)]
#[table(schema = "folder2", name = "keep", ident = keep2)]
struct Keep2 {
    id: i32,
}

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "enum")]
enum PublicEnum {
    Value1,
}

#[derive(Table)]
#[table(name = "table", ident = public_enum_table)]
struct PublicEnumTable {
    column: Option<PublicEnum>,
}

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(schema = "folder1", name = "enum")]
enum Folder1Enum {
    Value1,
}

#[derive(Table)]
#[table(name = "table", ident = folder1_enum_table)]
struct Folder1EnumTable {
    column: Option<Folder1Enum>,
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:131
#[tokio::test]
async fn enums_6() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "folder2", name = "enum")]
    enum Folder2Enum {
        Value1,
    }
    #[derive(Table)]
    #[table(name = "table")]
    struct Folder2EnumTable {
        column: Option<Folder2Enum>,
    }
    let folders = || Schema::new().table(keep1).table(keep2);

    assert_eq!(
        migrate_with_renames(
            &folders().table(folder1_enum_table),
            &folders().table(table),
            &[Rename::enum_("folder1.enum", "folder2.enum")],
        )
        .await,
        ["ALTER TYPE \"folder1\".\"enum\" SET SCHEMA \"folder2\";"]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:261
#[tokio::test]
async fn enums_11() {
    let folder = || Schema::new().table(keep1);
    assert_eq!(
        migrate_with_renames(
            &folder().table(folder1_enum_table),
            &folder().table(public_enum_table),
            &[Rename::enum_("folder1.enum", "public.enum")],
        )
        .await,
        ["ALTER TYPE \"folder1\".\"enum\" SET SCHEMA \"public\";"]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:290 and :443, which has a table
#[tokio::test]
async fn enums_12_and_enums_17() {
    let folder = || Schema::new().table(keep1);
    assert_eq!(
        migrate_with_renames(
            &folder().table(public_enum_table),
            &folder().table(folder1_enum_table),
            &[Rename::enum_("public.enum", "folder1.enum")],
        )
        .await,
        ["ALTER TYPE \"enum\" SET SCHEMA \"folder1\";"]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:320 and :408, which has a table
#[tokio::test]
async fn enums_13_and_enums_16() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "enum1")]
    enum Enum1 {
        Value1,
    }
    #[derive(Table)]
    #[table(name = "table", ident = enum1_table)]
    struct Enum1Table {
        column: Option<Enum1>,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "enum2")]
    enum Enum2 {
        Value1,
    }
    #[derive(Table)]
    #[table(name = "table")]
    struct Enum2Table {
        column: Option<Enum2>,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(enum1_table),
            &Schema::new().table(table),
            &[Rename::enum_("public.enum1", "public.enum2")],
        )
        .await,
        ["ALTER TYPE \"enum1\" RENAME TO \"enum2\";"]
    );
}

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(schema = "folder1", name = "enum1")]
enum Folder1Enum1 {
    Value1,
    Value4,
}

#[derive(Table)]
#[table(name = "table", ident = folder1_enum1_table)]
struct Folder1Enum1Table {
    column: Option<Folder1Enum1>,
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:346 and :528, which has a table
#[tokio::test]
async fn enums_14_and_enums_18() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "folder2", name = "enum2")]
    enum Folder2Enum2 {
        Value1,
        Value4,
    }
    #[derive(Table)]
    #[table(name = "table")]
    struct Folder2Enum2Table {
        column: Option<Folder2Enum2>,
    }
    let folders = || Schema::new().table(keep1).table(keep2);

    assert_eq!(
        migrate_with_renames(
            &folders().table(folder1_enum1_table),
            &folders().table(table),
            &[Rename::enum_("folder1.enum1", "folder2.enum2")],
        )
        .await,
        [
            "ALTER TYPE \"folder1\".\"enum1\" SET SCHEMA \"folder2\";",
            "ALTER TYPE \"folder2\".\"enum1\" RENAME TO \"enum2\";",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:377
#[tokio::test]
async fn enums_15() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "folder2", name = "enum2")]
    enum Folder2Enum2 {
        Value1,
        Value2,
        Value3,
        Value4,
    }
    #[derive(Table)]
    #[table(name = "table")]
    struct Folder2Enum2Table {
        column: Option<Folder2Enum2>,
    }
    let folders = || Schema::new().table(keep1).table(keep2);

    assert_eq!(
        migrate_with_renames(
            &folders().table(folder1_enum1_table),
            &folders().table(table),
            &[Rename::enum_("folder1.enum1", "folder2.enum2")],
        )
        .await,
        [
            "ALTER TYPE \"folder1\".\"enum1\" SET SCHEMA \"folder2\";",
            "ALTER TYPE \"folder2\".\"enum1\" RENAME TO \"enum2\";",
            "ALTER TYPE \"folder2\".\"enum2\" ADD VALUE 'value2' BEFORE 'value4';",
            "ALTER TYPE \"folder2\".\"enum2\" ADD VALUE 'value3' BEFORE 'value4';",
        ]
    );
}
