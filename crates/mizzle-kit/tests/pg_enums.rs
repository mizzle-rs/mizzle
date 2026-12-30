//! Enums that are created and dropped, ported from Drizzle's
//! `drizzle-kit/tests/postgres/pg-enums.test.ts`. Drizzle lists an enum on its own. Here it
//! follows from the columns that use it, so its statements stand beside those of a table.

mod migration;

use migration::{create, migrate, migrate_with_renames};
use mizzle::Schema;
use mizzle::prelude::*;
use mizzle_kit::Rename;

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "enum")]
enum Enum {
    Value,
}

#[derive(Table)]
#[table(name = "table")]
struct EnumTable {
    column: Option<Enum>,
}

const CREATE_ENUM_TABLE: &str = "CREATE TABLE \"table\" (\n\t\"column\" \"enum\"\n);\n";

// drizzle-kit/tests/postgres/pg-enums.test.ts:24 and :1094
#[tokio::test]
async fn enums_1_and_enums_as_ts_enum() {
    assert_eq!(
        create(&Schema::new().table(table)).await,
        ["CREATE TYPE \"enum\" AS ENUM('value');", CREATE_ENUM_TABLE]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:43
#[tokio::test]
async fn enums_2() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "enums_2", name = "enum")]
    enum FolderEnum {
        Value,
    }
    #[derive(Table)]
    #[table(name = "table")]
    struct FolderTable {
        column: Option<FolderEnum>,
    }

    assert_eq!(
        create(&Schema::new().table(table)).await,
        [
            "CREATE SCHEMA \"enums_2\";\n",
            "CREATE TYPE \"enums_2\".\"enum\" AS ENUM('value');",
            "CREATE TABLE \"table\" (\n\t\"column\" \"enums_2\".\"enum\"\n);\n",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:61 and :2517
#[tokio::test]
async fn enums_3_and_drop_enum() {
    assert_eq!(
        migrate(&Schema::new().table(table), &Schema::new()).await,
        ["DROP TABLE \"table\";", "DROP TYPE \"enum\";"]
    );
}

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(schema = "folder1", name = "enum")]
enum Folder1Enum {
    Value,
}

#[derive(Table)]
#[table(schema = "folder1", name = "table", ident = folder1_table)]
struct Folder1Table {
    column: Option<Folder1Enum>,
    #[column(default = Some(vec![Folder1Enum::Value]))]
    list: Option<Vec<Folder1Enum>>,
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:81
#[tokio::test]
async fn enums_4() {
    #[derive(Table)]
    #[table(schema = "folder1", name = "table", ident = without_enum)]
    struct WithoutEnum {}

    assert_eq!(
        migrate(
            &Schema::new().table(folder1_table),
            &Schema::new().table(without_enum)
        )
        .await,
        [
            "ALTER TABLE \"folder1\".\"table\" DROP COLUMN \"column\";",
            "ALTER TABLE \"folder1\".\"table\" DROP COLUMN \"list\";",
            "DROP TYPE \"folder1\".\"enum\";",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:101
#[tokio::test]
async fn enums_5() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "folder2", name = "enum")]
    enum Folder2Enum {
        Value,
    }
    #[derive(Table)]
    #[table(schema = "folder2", name = "table", ident = folder2_table)]
    struct Folder2Table {
        column: Option<Folder2Enum>,
        #[column(default = Some(vec![Folder2Enum::Value]))]
        list: Option<Vec<Folder2Enum>>,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(folder1_table),
            &Schema::new().table(folder2_table),
            &[Rename::schema("folder1", "folder2")]
        )
        .await,
        ["ALTER SCHEMA \"folder1\" RENAME TO \"folder2\";\n"]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:570
#[tokio::test]
async fn enums_19() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "my_enum")]
    enum MyEnum {
        #[mizzle(label = "escape's quotes")]
        Quotes,
    }
    #[derive(Table)]
    #[table(name = "table")]
    struct MyTable {
        column: Option<MyEnum>,
    }

    assert_eq!(
        create(&Schema::new().table(table)).await,
        [
            "CREATE TYPE \"my_enum\" AS ENUM('escape''s quotes');",
            "CREATE TABLE \"table\" (\n\t\"column\" \"my_enum\"\n);\n",
        ]
    );
}

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "my_enum")]
enum Count {
    One,
    Two,
    Three,
}

/// Keeps `my_enum` in the database.
#[derive(Table)]
#[table(name = "other")]
struct Other {
    column: Option<Count>,
}

#[derive(Table)]
#[table(name = "table", ident = only_id)]
struct OnlyId {
    #[column(primary_key, sql_type = "serial")]
    id: i32,
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:589
#[tokio::test]
async fn enums_20() {
    #[derive(Table)]
    #[table(name = "table", ident = with_columns)]
    struct WithColumns {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        col1: Option<Count>,
        col2: Option<i32>,
    }

    assert_eq!(
        migrate(
            &Schema::new().table(other).table(only_id),
            &Schema::new().table(other).table(with_columns)
        )
        .await,
        [
            "ALTER TABLE \"table\" ADD COLUMN \"col1\" \"my_enum\";",
            "ALTER TABLE \"table\" ADD COLUMN \"col2\" integer;",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:624
#[tokio::test]
async fn enums_21() {
    #[derive(Table)]
    #[table(name = "table", ident = with_arrays)]
    struct WithArrays {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        col1: Option<Vec<Count>>,
        col2: Option<Vec<i32>>,
    }

    assert_eq!(
        migrate(
            &Schema::new().table(other).table(only_id),
            &Schema::new().table(other).table(with_arrays)
        )
        .await,
        [
            "ALTER TABLE \"table\" ADD COLUMN \"col1\" \"my_enum\"[];",
            "ALTER TABLE \"table\" ADD COLUMN \"col2\" integer[];",
        ]
    );
}

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(schema = "enum_columns", name = "e")]
enum Letter {
    A,
    B,
}

#[derive(Table)]
#[table(schema = "enum_columns", name = "other", ident = other_letters)]
struct OtherLetter {
    column: Option<Letter>,
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:659
#[tokio::test]
async fn enums_22() {
    #[derive(Table)]
    #[table(name = "table")]
    struct LetterTable {
        en: Option<Letter>,
    }

    assert_eq!(
        migrate(
            &Schema::new().table(other_letters),
            &Schema::new().table(other_letters).table(table)
        )
        .await,
        ["CREATE TABLE \"table\" (\n\t\"en\" \"enum_columns\".\"e\"\n);\n"]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:687
#[tokio::test]
async fn enums_23() {
    #[derive(Table)]
    #[table(name = "table")]
    struct LetterTable {
        en1: Option<Vec<Letter>>,
        en2: Option<Vec<Vec<Letter>>>,
    }

    assert_eq!(
        migrate(
            &Schema::new().table(other_letters),
            &Schema::new().table(other_letters).table(table)
        )
        .await,
        [
            "CREATE TABLE \"table\" (\n\t\"en1\" \"enum_columns\".\"e\"[],\n\t\"en2\" \"enum_columns\".\"e\"[][]\n);\n"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:718 and :2604, whose names start with `char`
#[tokio::test]
async fn enums_24_and_issue_5932() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "enums_24", name = "char_enum")]
    enum CharEnum {
        A,
        B,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "characteristics_type")]
    enum CharacteristicsType {
        A,
        B,
    }
    #[derive(Table)]
    #[table(schema = "enums_24", name = "table")]
    struct CharTable {
        en: Option<CharEnum>,
    }
    #[derive(Table)]
    #[table(name = "things")]
    struct Thing {
        kind: Option<CharacteristicsType>,
    }

    assert_eq!(
        create(&Schema::new().table(table).table(things)).await,
        [
            "CREATE SCHEMA \"enums_24\";\n",
            "CREATE TYPE \"enums_24\".\"char_enum\" AS ENUM('a', 'b');",
            "CREATE TYPE \"characteristics_type\" AS ENUM('a', 'b');",
            "CREATE TABLE \"enums_24\".\"table\" (\n\t\"en\" \"enums_24\".\"char_enum\"\n);\n",
            "CREATE TABLE \"things\" (\n\t\"kind\" \"characteristics_type\"\n);\n",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:2367
#[tokio::test]
async fn add_column_with_same_name_as_enum() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "status")]
    enum Status {
        Inactive,
        Active,
        Banned,
    }
    #[derive(Table)]
    #[table(name = "other")]
    struct OtherStatus {
        status: Option<Status>,
    }
    #[derive(Table)]
    #[table(name = "table1", ident = before)]
    struct Before {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
    }
    #[derive(Table)]
    #[table(name = "table1")]
    struct Table1 {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        #[column(default = Some(Status::Inactive))]
        status: Option<Status>,
    }
    #[derive(Table)]
    #[table(name = "table2")]
    struct Table2 {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        #[column(default = Some(Status::Inactive))]
        status: Option<Status>,
    }

    assert_eq!(
        migrate(
            &Schema::new().table(other).table(before),
            &Schema::new().table(other).table(table1).table(table2)
        )
        .await,
        [
            "CREATE TABLE \"table2\" (\n\t\"id\" serial PRIMARY KEY,\n\t\"status\" \"status\" DEFAULT 'inactive'::\"status\"\n);\n",
            "ALTER TABLE \"table1\" ADD COLUMN \"status\" \"status\" DEFAULT 'inactive'::\"status\";",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:2462
#[tokio::test]
async fn enums_defaults() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "en1")]
    enum Enum1 {
        Active,
        Inactive,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "en2")]
    enum Enum2 {
        Active,
        Inactive,
    }
    #[derive(Table)]
    #[table(name = "table")]
    struct WithDefaults {
        #[column(default = Some(Enum1::Active))]
        col1: Option<Enum1>,
        #[column(default = Some(Enum2::Inactive))]
        col2: Option<Enum2>,
    }

    assert_eq!(
        create(&Schema::new().table(table)).await,
        [
            "CREATE TYPE \"en1\" AS ENUM('active', 'inactive');",
            "CREATE TYPE \"en2\" AS ENUM('active', 'inactive');",
            "CREATE TABLE \"table\" (\n\t\"col1\" \"en1\" DEFAULT 'active'::\"en1\",\n\t\"col2\" \"en2\" DEFAULT 'inactive'::\"en2\"\n);\n",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:2496
#[tokio::test]
async fn enums_camelcase() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "camelCase")]
    enum CamelCase {
        Active,
        Inactive,
    }
    #[derive(Table)]
    #[table(name = "table")]
    struct WithDefault {
        #[column(default = Some(CamelCase::Active))]
        col1: Option<CamelCase>,
    }

    assert_eq!(
        create(&Schema::new().table(table)).await,
        [
            "CREATE TYPE \"camelCase\" AS ENUM('active', 'inactive');",
            "CREATE TABLE \"table\" (\n\t\"col1\" \"camelCase\" DEFAULT 'active'::\"camelCase\"\n);\n",
        ]
    );
}

#[tokio::test]
async fn an_enum_in_a_schema_can_have_the_name_of_a_built_in_type() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "enum_names", name = "serial")]
    enum Serial {
        First,
    }
    #[derive(Table)]
    #[table(name = "table")]
    struct WithSerial {
        kind: Serial,
        // The cast that a migration adds is there already.
        #[column(default = sql!("'first'::\"enum_names\".\"serial\""))]
        second: Serial,
    }
    #[derive(Table)]
    #[table(name = "table", ident = with_text)]
    struct WithText {
        kind: String,
        second: String,
    }

    let with_enum = Schema::new().table(table);
    assert_eq!(
        create(&with_enum).await,
        [
            "CREATE SCHEMA \"enum_names\";\n",
            "CREATE TYPE \"enum_names\".\"serial\" AS ENUM('first');",
            "CREATE TABLE \"table\" (\n\t\"kind\" \"enum_names\".\"serial\" NOT NULL,\n\t\"second\" \"enum_names\".\"serial\" DEFAULT 'first'::\"enum_names\".\"serial\" NOT NULL\n);\n",
        ]
    );
    // It has no sequence, which a serial would lose here.
    assert_eq!(
        migrate(&with_enum, &Schema::new().table(with_text)).await,
        [
            "ALTER TABLE \"table\" ALTER COLUMN \"kind\" SET DATA TYPE text USING \"kind\"::text;",
            "ALTER TABLE \"table\" ALTER COLUMN \"second\" DROP DEFAULT;",
            "ALTER TABLE \"table\" ALTER COLUMN \"second\" SET DATA TYPE text USING \"second\"::text;",
            "DROP TYPE \"enum_names\".\"serial\";",
            "DROP SCHEMA \"enum_names\";\n",
        ]
    );
}
