//! A generated column with a key or an index that gets another expression, because a column
//! in it was renamed. Ported from `pg-constraints.test.ts` and `pg-indexes.test.ts` in
//! `drizzle-kit/tests/postgres`. Unlike in Drizzle, a new column that is `not null` in the
//! schema gets `NOT NULL`.

mod migration;

use migration::{migrate, migrate_with_renames};
use mizzle::prelude::*;
use mizzle::{Index, IntoSchemaTable, Schema, define};
use mizzle_kit::Rename;

#[derive(Table)]
#[table(name = "table", ident = old_table)]
struct Old {
    #[column(sql_type = "uuid")]
    uid: String,
    #[column(sql_type = "timestamp")]
    column1: Option<String>,
    #[column(sql_type = "timestamp")]
    column2: Option<String>,
    #[column(generated = and([is_null(old_table.column1), is_null(old_table.column2)]))]
    bool: bool,
}

#[derive(Table)]
#[table(name = "table", ident = new_table)]
struct New {
    #[column(sql_type = "uuid")]
    uid: String,
    #[column(sql_type = "timestamp")]
    column1: Option<String>,
    #[column(sql_type = "timestamp")]
    column3: Option<String>,
    #[column(generated = and([is_null(new_table.column1), is_null(new_table.column3)]))]
    bool: bool,
}

const RENAME: &str = r#"ALTER TABLE "table" RENAME COLUMN "column2" TO "column3";"#;
const DROP_BOOL: &str = r#"ALTER TABLE "table" DROP COLUMN "bool";"#;
const ADD_BOOL: &str = r#"ALTER TABLE "table" ADD COLUMN "bool" boolean GENERATED ALWAYS AS (((("table"."column1" is null)) and (("table"."column3" is null)))) STORED NOT NULL;"#;

/// The statements after `column2` became `column3`.
async fn rename_column2(from: impl IntoSchemaTable, to: impl IntoSchemaTable) -> Vec<String> {
    migrate_with_renames(
        &Schema::new().table(from),
        &Schema::new().table(to),
        &[Rename::column("public.table.column2", "column3")],
    )
    .await
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2331
#[tokio::test]
async fn generated_and_fk() {
    #[derive(Table)]
    #[table(name = "table_with_gen", ident = old_with_gen)]
    struct OldWithGen {
        #[column(sql_type = "timestamp")]
        column1: Option<String>,
        #[column(sql_type = "timestamp")]
        column2: Option<String>,
        #[column(generated = is_null(old_with_gen.column1))]
        bool: bool,
    }
    #[derive(Table)]
    #[table(name = "table_with_gen", ident = new_with_gen)]
    struct NewWithGen {
        #[column(sql_type = "timestamp")]
        column1: Option<String>,
        #[column(sql_type = "timestamp")]
        column2: Option<String>,
        #[column(generated = is_null(new_with_gen.column2))]
        bool: bool,
    }
    #[derive(Table)]
    #[table(name = "table", ident = flags)]
    struct Flag {
        bool: Option<bool>,
    }
    let from = Schema::new()
        .table(define(old_with_gen).unique(old_with_gen.bool))
        .table(define(flags).foreign_key(flags.bool, old_with_gen.bool));
    let to = Schema::new()
        .table(define(new_with_gen).unique(new_with_gen.bool))
        .table(define(flags).foreign_key(flags.bool, new_with_gen.bool));

    assert_eq!(
        migrate(&from, &to).await,
        [
            r#"ALTER TABLE "table" DROP CONSTRAINT "table_bool_table_with_gen_bool_fkey";"#,
            r#"ALTER TABLE "table_with_gen" DROP COLUMN "bool";"#,
            r#"ALTER TABLE "table_with_gen" ADD COLUMN "bool" boolean GENERATED ALWAYS AS (("table_with_gen"."column2" is null)) STORED NOT NULL;"#,
            r#"ALTER TABLE "table_with_gen" ADD CONSTRAINT "table_with_gen_bool_key" UNIQUE("bool");"#,
            r#"ALTER TABLE "table" ADD CONSTRAINT "table_bool_table_with_gen_bool_fkey" FOREIGN KEY ("bool") REFERENCES "table_with_gen"("bool");"#,
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2377
#[tokio::test]
async fn generated_and_unique() {
    let from = define(old_table).unique(old_table.bool);
    let to = define(new_table).unique(new_table.bool);

    assert_eq!(
        rename_column2(from, to).await,
        [
            RENAME,
            DROP_BOOL,
            ADD_BOOL,
            r#"ALTER TABLE "table" ADD CONSTRAINT "table_bool_key" UNIQUE("bool");"#,
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2425
#[tokio::test]
async fn generated_and_pk() {
    #[derive(Table)]
    #[table(name = "table", ident = old_with_key)]
    struct OldWithKey {
        #[column(sql_type = "timestamp")]
        column1: Option<String>,
        #[column(sql_type = "timestamp")]
        column2: Option<String>,
        #[column(primary_key, generated = and([is_null(old_with_key.column1), is_null(old_with_key.column2)]))]
        bool: bool,
    }
    #[derive(Table)]
    #[table(name = "table", ident = new_with_key)]
    struct NewWithKey {
        #[column(sql_type = "timestamp")]
        column1: Option<String>,
        #[column(sql_type = "timestamp")]
        column3: Option<String>,
        #[column(primary_key, generated = and([is_null(new_with_key.column1), is_null(new_with_key.column3)]))]
        bool: bool,
    }

    assert_eq!(
        rename_column2(old_with_key, new_with_key).await,
        [
            RENAME,
            DROP_BOOL,
            r#"ALTER TABLE "table" ADD COLUMN "bool" boolean PRIMARY KEY GENERATED ALWAYS AS (((("table"."column1" is null)) and (("table"."column3" is null)))) STORED;"#,
        ]
    );
}

// drizzle-kit/tests/postgres/pg-indexes.test.ts:531
#[tokio::test]
async fn index_4() {
    let from = define(old_table)
        .index(Index::on((old_table.uid, old_table.bool)).name("table_uid_bool_idx"));
    let to = define(new_table)
        .index(Index::on((new_table.uid, new_table.bool)).name("table_uid_bool_idx"));

    assert_eq!(
        rename_column2(from, to).await,
        [
            RENAME,
            DROP_BOOL,
            ADD_BOOL,
            r#"CREATE INDEX "table_uid_bool_idx" ON "table" ("uid","bool");"#,
        ]
    );
}
