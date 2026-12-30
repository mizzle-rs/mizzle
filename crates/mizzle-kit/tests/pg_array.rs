//! Array columns, ported from Drizzle's
//! `drizzle-kit/tests/postgres/pg-array.test.ts`.

mod migration;

use jiff::civil::{Date, DateTime, date};
use migration::{create, migrate, migrate_rows, statements};
use mizzle::prelude::*;
use mizzle::{IntoSchemaTable, Schema};
use serde_json::json;
use uuid::Uuid;

#[derive(Table)]
#[table(name = "test")]
struct Before {
    #[column(primary_key, sql_type = "serial")]
    id: i32,
}

/// The statements that add the other columns of `after` to `test`.
async fn add_columns(after: impl IntoSchemaTable) -> Vec<String> {
    migrate(&Schema::new().table(test), &Schema::new().table(after)).await
}

// drizzle-kit/tests/postgres/pg-array.test.ts:36 and pg-columns.test.ts:780
#[tokio::test]
async fn array_1_empty_array_default() {
    #[derive(Table)]
    #[table(name = "test", ident = after)]
    struct After {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        #[column(default = Some(vec![]))]
        values: Option<Vec<i32>>,
    }

    assert_eq!(
        add_columns(after).await,
        ["ALTER TABLE \"test\" ADD COLUMN \"values\" integer[] DEFAULT '{}'::integer[];"]
    );
}

// drizzle-kit/tests/postgres/pg-array.test.ts:59 and pg-columns.test.ts:808
#[tokio::test]
async fn array_2_integer_array_default() {
    #[derive(Table)]
    #[table(name = "test", ident = after)]
    struct After {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        #[column(default = Some(vec![1, 2, 3]))]
        values: Option<Vec<i32>>,
    }

    assert_eq!(
        add_columns(after).await,
        ["ALTER TABLE \"test\" ADD COLUMN \"values\" integer[] DEFAULT '{1,2,3}'::integer[];"]
    );
}

// drizzle-kit/tests/postgres/pg-array.test.ts:82
#[tokio::test]
async fn array_3_bigint_array_default() {
    #[derive(Table)]
    #[table(name = "test", ident = after)]
    struct After {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        #[column(default = Some(vec![1, 2, 3]))]
        values: Option<Vec<i64>>,
    }

    assert_eq!(
        add_columns(after).await,
        ["ALTER TABLE \"test\" ADD COLUMN \"values\" bigint[] DEFAULT '{1,2,3}'::bigint[];"]
    );
}

// drizzle-kit/tests/postgres/pg-array.test.ts:105
#[tokio::test]
async fn array_4_boolean_array_default() {
    #[derive(Table)]
    #[table(name = "test", ident = after)]
    struct After {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        #[column(default = Some(vec![true, false, true]))]
        values: Option<Vec<bool>>,
    }

    assert_eq!(
        add_columns(after).await,
        ["ALTER TABLE \"test\" ADD COLUMN \"values\" boolean[] DEFAULT '{t,f,t}'::boolean[];"]
    );
}

// drizzle-kit/tests/postgres/pg-array.test.ts:130
#[tokio::test]
async fn array_5_multi_dimensional_array_default() {
    #[derive(Table)]
    #[table(name = "test", ident = after)]
    struct After {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        #[column(default = Some(vec![vec![1, 2], vec![3, 4]]))]
        values: Option<Vec<Vec<i32>>>,
    }

    assert_eq!(
        add_columns(after).await,
        [
            "ALTER TABLE \"test\" ADD COLUMN \"values\" integer[][] DEFAULT '{{1,2},{3,4}}'::integer[];"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-array.test.ts:155
#[tokio::test]
async fn array_6_date_array_default() {
    #[derive(Table)]
    #[table(name = "test", ident = after)]
    struct After {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        #[column(default = Some(vec![date(2024, 8, 6), date(2024, 8, 7)]))]
        values: Option<Vec<Date>>,
    }

    assert_eq!(
        add_columns(after).await,
        [
            "ALTER TABLE \"test\" ADD COLUMN \"values\" date[] DEFAULT '{2024-08-06,2024-08-07}'::date[];"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-array.test.ts:180. Drizzle writes `00:00:00.000`,
// the milliseconds of a JavaScript `Date`.
#[tokio::test]
async fn array_7_timestamp_array_default() {
    #[derive(Table)]
    #[table(name = "test", ident = after)]
    struct After {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        #[column(
            sql_type = "timestamp[]",
            default = Some(vec![date(2024, 8, 6).at(0, 0, 0, 0), date(2024, 8, 7).at(0, 0, 0, 0)])
        )]
        values: Option<Vec<DateTime>>,
    }

    assert_eq!(
        add_columns(after).await,
        [
            "ALTER TABLE \"test\" ADD COLUMN \"values\" timestamp[] DEFAULT '{\"2024-08-06 00:00:00\",\"2024-08-07 00:00:00\"}'::timestamp[];"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-array.test.ts:205
#[tokio::test]
async fn array_8_json_array_default() {
    #[derive(Table)]
    #[table(name = "test", ident = after)]
    struct After {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        #[column(sql_type = "json[]", default = Some(vec![json!({ "a": 1 }), json!({ "b": 2 })]))]
        values: Option<Vec<serde_json::Value>>,
    }

    assert_eq!(
        add_columns(after).await,
        [
            r#"ALTER TABLE "test" ADD COLUMN "values" json[] DEFAULT '{"{\"a\":1}","{\"b\":2}"}'::json[];"#
        ]
    );
}

// drizzle-kit/tests/postgres/pg-array.test.ts:230
#[tokio::test]
async fn array_9_text_array_default() {
    #[derive(Table)]
    #[table(name = "test", ident = after)]
    struct After {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        #[column(default = Some(vec!["abc".to_owned(), "def".to_owned()]))]
        values: Option<Vec<String>>,
    }

    assert_eq!(
        add_columns(after).await,
        ["ALTER TABLE \"test\" ADD COLUMN \"values\" text[] DEFAULT '{abc,def}'::text[];"]
    );
}

// drizzle-kit/tests/postgres/pg-array.test.ts:253
#[tokio::test]
async fn array_10_uuid_array_default() {
    #[derive(Table)]
    #[table(name = "test", ident = after)]
    struct After {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        #[column(default = Some(vec![
            Uuid::from_u128(0xa0ee_bc99_9c0b_4ef8_bb6d_6bb9_bd38_0a11),
            Uuid::from_u128(0xb0ee_bc99_9c0b_4ef8_bb6d_cbb9_bd38_0a11),
        ]))]
        values: Option<Vec<Uuid>>,
    }

    assert_eq!(
        add_columns(after).await,
        [
            "ALTER TABLE \"test\" ADD COLUMN \"values\" uuid[] DEFAULT '{a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11,b0eebc99-9c0b-4ef8-bb6d-cbb9bd380a11}'::uuid[];"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-array.test.ts:338
#[tokio::test]
async fn array_13_not_null() {
    #[derive(Table)]
    #[table(name = "table1")]
    struct Table1 {
        #[column(sql_type = "varchar(20)[]")]
        values: Vec<String>,
    }

    assert_eq!(
        create(&Schema::new().table(table1)).await,
        ["CREATE TABLE \"table1\" (\n\t\"values\" varchar(20)[] NOT NULL\n);\n"]
    );
}

// drizzle-kit/tests/postgres/pg-array.test.ts:474. Drizzle's custom type writes the
// brackets itself, here the attribute does.
#[tokio::test]
async fn a_custom_type_with_brackets_in_its_name_is_an_array_column() {
    #[derive(Table)]
    #[table(name = "test", ident = custom)]
    struct Custom {
        #[column(sql_type = "text[]", default = Some(vec!["a".to_owned()]))]
        values: Option<Vec<String>>,
        #[column(sql_type = "text[3]")]
        three_values: Option<Vec<String>>,
    }

    assert_eq!(
        create(&Schema::new().table(custom)).await,
        [
            "CREATE TABLE \"test\" (\n\t\"values\" text[] DEFAULT '{a}'::text[],\n\t\"three_values\" text[]\n);\n"
        ]
    );
}

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "test_enum")]
enum Letter {
    A,
    B,
    C,
}

// drizzle-kit/tests/postgres/pg-array.test.ts:281 and :310
#[tokio::test]
async fn array_11_and_12_enum_array_default() {
    /// Keeps the enum in the database, where Drizzle lists it on its own.
    #[derive(Table)]
    #[table(name = "other")]
    struct Other {
        letter: Letter,
    }
    #[derive(Table)]
    #[table(name = "test", ident = before)]
    struct Before {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
    }
    #[derive(Table)]
    #[table(name = "test", ident = after)]
    struct After {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        #[column(default = Some(vec![Letter::A, Letter::B, Letter::C]))]
        values: Option<Vec<Letter>>,
        #[column(default = Some(vec![Letter::A, Letter::B]))]
        two_values: Option<Vec<Letter>>,
    }

    assert_eq!(
        migrate(
            &Schema::new().table(other).table(before),
            &Schema::new().table(other).table(after)
        )
        .await,
        [
            "ALTER TABLE \"test\" ADD COLUMN \"values\" \"test_enum\"[] DEFAULT '{a,b,c}'::\"test_enum\"[];",
            "ALTER TABLE \"test\" ADD COLUMN \"two_values\" \"test_enum\"[] DEFAULT '{a,b}'::\"test_enum\"[];",
        ]
    );
}

#[derive(Table)]
#[table(name = "test", ident = one_text)]
struct OneText {
    values: Option<String>,
}

#[derive(Table)]
#[table(name = "test", ident = many_texts)]
struct ManyTexts {
    values: Option<Vec<String>>,
}

// drizzle-kit/tests/postgres/pg-array.test.ts:355. The cast reads the text as an array.
#[tokio::test]
async fn a_text_column_that_becomes_an_array_or_back_gets_a_type_change_that_runs() {
    #[derive(Table)]
    #[table(name = "test", ident = one_default)]
    struct OneDefault {
        #[column(default = Some("a".to_owned()))]
        values: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "test", ident = many_defaults)]
    struct ManyDefaults {
        #[column(default = Some(vec!["a".to_owned()]))]
        values: Option<Vec<String>>,
    }
    let one = Schema::new().table(one_text);
    let many = Schema::new().table(many_texts);
    let query = "select \"values\"::text from test";

    let (statements, rows) =
        migrate_rows(&one, &many, "insert into test values ('{a}')", query).await;
    assert_eq!(
        statements,
        [
            "ALTER TABLE \"test\" ALTER COLUMN \"values\" SET DATA TYPE text[] USING \"values\"::text[];"
        ]
    );
    assert_eq!(rows, ["{a}"]);

    let (statements, rows) = migrate_rows(
        &Schema::new().table(one_default),
        &Schema::new().table(many_defaults),
        "insert into test values ('{a}')",
        query,
    )
    .await;
    assert_eq!(
        statements,
        [
            "ALTER TABLE \"test\" ALTER COLUMN \"values\" DROP DEFAULT;",
            "ALTER TABLE \"test\" ALTER COLUMN \"values\" SET DATA TYPE text[] USING \"values\"::text[];",
            "ALTER TABLE \"test\" ALTER COLUMN \"values\" SET DEFAULT '{a}'::text[];",
        ]
    );
    assert_eq!(rows, ["{a}"]);

    let (statements, rows) =
        migrate_rows(&many, &one, "insert into test values ('{a,b}')", query).await;
    assert_eq!(
        statements,
        ["ALTER TABLE \"test\" ALTER COLUMN \"values\" SET DATA TYPE text USING \"values\"::text;"]
    );
    assert_eq!(rows, ["{a,b}"]);
}

#[derive(Table)]
#[table(name = "test", ident = one_integer)]
struct OneInteger {
    values: Option<i32>,
}

#[derive(Table)]
#[table(name = "test", ident = many_integers)]
struct ManyIntegers {
    values: Option<Vec<i32>>,
}

// drizzle-kit/tests/postgres/pg-array.test.ts:400
#[tokio::test]
async fn a_change_between_two_array_dimension_counts_gets_a_type_change() {
    #[derive(Table)]
    #[table(name = "test", ident = grid)]
    struct Grid {
        values: Option<Vec<Vec<i32>>>,
    }

    assert_eq!(
        migrate(
            &Schema::new().table(many_integers),
            &Schema::new().table(grid)
        )
        .await,
        [
            "ALTER TABLE \"test\" ALTER COLUMN \"values\" SET DATA TYPE integer[][] USING \"values\"::integer[][];"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-array.test.ts:461. Postgres refuses this cast, and the
// user writes another one into the migration.
#[test]
fn an_integer_column_that_becomes_an_array_gets_a_type_change_with_a_plain_cast() {
    assert_eq!(
        statements(
            &Schema::new().table(one_integer),
            &Schema::new().table(many_integers)
        ),
        [
            "ALTER TABLE \"test\" ALTER COLUMN \"values\" SET DATA TYPE integer[] USING \"values\"::integer[];"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-array.test.ts:430. Postgres has no cast from an enum to an
// array of it, so the value becomes a text first. That only works for a text such as `{ok}`,
// so the table has no rows here.
#[tokio::test]
async fn an_enum_column_that_becomes_an_array_gets_a_type_change_that_runs() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "mood")]
    enum Mood {
        Ok,
        Sad,
    }
    #[derive(Table)]
    #[table(name = "test", ident = one_mood)]
    struct OneMood {
        values: Option<Mood>,
    }
    #[derive(Table)]
    #[table(name = "test", ident = many_moods)]
    struct ManyMoods {
        values: Option<Vec<Mood>>,
    }
    #[derive(Table)]
    #[table(name = "test", ident = one_default)]
    struct OneDefault {
        #[column(default = Some(Mood::Ok))]
        values: Option<Mood>,
    }
    #[derive(Table)]
    #[table(name = "test", ident = many_defaults)]
    struct ManyDefaults {
        #[column(default = Some(vec![Mood::Ok]))]
        values: Option<Vec<Mood>>,
    }

    assert_eq!(
        migrate(
            &Schema::new().table(one_mood),
            &Schema::new().table(many_moods)
        )
        .await,
        [
            "ALTER TABLE \"test\" ALTER COLUMN \"values\" SET DATA TYPE \"mood\"[] USING \"values\"::text::\"mood\"[];"
        ]
    );
    assert_eq!(
        migrate(
            &Schema::new().table(one_default),
            &Schema::new().table(many_defaults)
        )
        .await,
        [
            "ALTER TABLE \"test\" ALTER COLUMN \"values\" DROP DEFAULT;",
            "ALTER TABLE \"test\" ALTER COLUMN \"values\" SET DATA TYPE \"mood\"[] USING \"values\"::text::\"mood\"[];",
            "ALTER TABLE \"test\" ALTER COLUMN \"values\" SET DEFAULT '{ok}'::\"mood\"[];",
        ]
    );
}
