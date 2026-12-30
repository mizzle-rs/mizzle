//! Sequences, ported from Drizzle's `drizzle-kit/tests/postgres/pg-sequences.test.ts`. The
//! table `keep` keeps the Postgres schema that Drizzle lists on its own.

mod migration;

use migration::{create, migrate, migrate_with_renames};
use mizzle::prelude::*;
use mizzle::{Schema, Sequence};
use mizzle_kit::Rename;

#[derive(Table)]
#[table(schema = "custom", name = "keep")]
struct Keep {
    id: i32,
}

fn only(sequence: Sequence) -> Schema {
    Schema::new().sequence(sequence)
}

/// The Postgres schema `custom` without a sequence.
fn custom_schema() -> Schema {
    Schema::new().table(keep)
}

fn from_100(name: &'static str) -> Sequence {
    Sequence::new(name).start_with(100)
}

fn all_fields(name: &'static str) -> Sequence {
    from_100(name)
        .max_value(10000)
        .min_value(100)
        .cycle()
        .cache(10)
        .increment(2)
}

// drizzle-kit/tests/postgres/pg-sequences.test.ts:22
#[tokio::test]
async fn create_sequence() {
    assert_eq!(
        create(&only(from_100("name"))).await,
        [
            "CREATE SEQUENCE \"public\".\"name\" INCREMENT BY 1 MINVALUE 1 MAXVALUE 9223372036854775807 START WITH 100 CACHE 1;"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-sequences.test.ts:41
#[tokio::test]
async fn create_sequence_all_fields() {
    assert_eq!(
        create(&only(all_fields("name"))).await,
        [
            "CREATE SEQUENCE \"public\".\"name\" INCREMENT BY 2 MINVALUE 100 MAXVALUE 10000 START WITH 100 CACHE 10 CYCLE;"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-sequences.test.ts:68
#[tokio::test]
async fn create_sequence_custom_schema() {
    let to = custom_schema().sequence(from_100("name").schema("custom"));
    assert_eq!(
        migrate(&custom_schema(), &to).await,
        [
            "CREATE SEQUENCE \"custom\".\"name\" INCREMENT BY 1 MINVALUE 1 MAXVALUE 9223372036854775807 START WITH 100 CACHE 1;"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-sequences.test.ts:88
#[tokio::test]
async fn create_sequence_custom_schema_and_all_fields() {
    let to = custom_schema().sequence(all_fields("name").schema("custom"));
    assert_eq!(
        migrate(&custom_schema(), &to).await,
        [
            "CREATE SEQUENCE \"custom\".\"name\" INCREMENT BY 2 MINVALUE 100 MAXVALUE 10000 START WITH 100 CACHE 10 CYCLE;"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-sequences.test.ts:115
#[tokio::test]
async fn drop_sequence() {
    assert_eq!(
        migrate(&only(from_100("name")), &Schema::new()).await,
        ["DROP SEQUENCE \"public\".\"name\";"]
    );
}

// drizzle-kit/tests/postgres/pg-sequences.test.ts:134
#[tokio::test]
async fn drop_sequence_custom_schema() {
    let from = custom_schema().sequence(from_100("name").schema("custom"));
    assert_eq!(
        migrate(&from, &custom_schema()).await,
        ["DROP SEQUENCE \"custom\".\"name\";"]
    );
}

// drizzle-kit/tests/postgres/pg-sequences.test.ts:156
#[tokio::test]
async fn rename_sequence() {
    assert_eq!(
        migrate_with_renames(
            &only(from_100("name")),
            &only(from_100("name_new")),
            &[Rename::sequence("public.name", "public.name_new")],
        )
        .await,
        ["ALTER SEQUENCE \"name\" RENAME TO \"name_new\";"]
    );
}

// drizzle-kit/tests/postgres/pg-sequences.test.ts:179
#[tokio::test]
async fn rename_sequence_in_custom_schema() {
    assert_eq!(
        migrate_with_renames(
            &custom_schema().sequence(from_100("name").schema("custom")),
            &custom_schema().sequence(from_100("name_new").schema("custom")),
            &[Rename::sequence("custom.name", "custom.name_new")],
        )
        .await,
        ["ALTER SEQUENCE \"custom\".\"name\" RENAME TO \"name_new\";"]
    );
}

// drizzle-kit/tests/postgres/pg-sequences.test.ts:204
#[tokio::test]
async fn move_sequence_between_schemas_1() {
    assert_eq!(
        migrate_with_renames(
            &custom_schema().sequence(from_100("name")),
            &custom_schema().sequence(from_100("name").schema("custom")),
            &[Rename::sequence("public.name", "custom.name")],
        )
        .await,
        ["ALTER SEQUENCE \"name\" SET SCHEMA \"custom\";"]
    );
}

// drizzle-kit/tests/postgres/pg-sequences.test.ts:228
#[tokio::test]
async fn move_sequence_between_schemas_2() {
    assert_eq!(
        migrate_with_renames(
            &custom_schema().sequence(from_100("name").schema("custom")),
            &custom_schema().sequence(from_100("name")),
            &[Rename::sequence("custom.name", "public.name")],
        )
        .await,
        ["ALTER SEQUENCE \"custom\".\"name\" SET SCHEMA \"public\";"]
    );
}

// drizzle-kit/tests/postgres/pg-sequences.test.ts:252
#[tokio::test]
async fn a_sequence_that_moves_to_another_schema_with_a_new_name_and_new_fields_writes_sql_that_runs()
 {
    let new = from_100("name_new").schema("custom").increment(4);
    assert_eq!(
        migrate_with_renames(
            &custom_schema().sequence(from_100("name").increment(2)),
            &custom_schema().sequence(new),
            &[Rename::sequence("public.name", "custom.name_new")],
        )
        .await,
        [
            "ALTER SEQUENCE \"name\" SET SCHEMA \"custom\";",
            "ALTER SEQUENCE \"custom\".\"name\" RENAME TO \"name_new\";",
            "ALTER SEQUENCE \"custom\".\"name_new\" INCREMENT BY 4 MINVALUE 1 MAXVALUE 9223372036854775807 START WITH 100 CACHE 1;",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-sequences.test.ts:290
#[tokio::test]
async fn alter_sequence() {
    let to = only(Sequence::new("name").start_with(105));
    assert_eq!(
        migrate(&only(from_100("name")), &to).await,
        [
            "ALTER SEQUENCE \"name\" INCREMENT BY 1 MINVALUE 1 MAXVALUE 9223372036854775807 START WITH 105 CACHE 1;"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-sequences.test.ts:309
#[tokio::test]
async fn full_sequence_no_changes() {
    let schema = only(all_fields("my_seq"));
    assert_eq!(migrate(&schema, &schema).await, Vec::<String>::new());
}

// drizzle-kit/tests/postgres/pg-sequences.test.ts:342
#[tokio::test]
async fn basic_sequence_change_fields() {
    let to = only(all_fields("my_seq").max_value(100_000).increment(4));
    assert_eq!(
        migrate(&only(all_fields("my_seq")), &to).await,
        [
            "ALTER SEQUENCE \"my_seq\" INCREMENT BY 4 MINVALUE 100 MAXVALUE 100000 START WITH 100 CACHE 10 CYCLE;"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-sequences.test.ts:377
#[tokio::test]
async fn basic_sequence_change_name() {
    assert_eq!(
        migrate_with_renames(
            &only(all_fields("my_seq")),
            &only(all_fields("my_seq2")),
            &[Rename::sequence("public.my_seq", "public.my_seq2")],
        )
        .await,
        ["ALTER SEQUENCE \"my_seq\" RENAME TO \"my_seq2\";"]
    );
}

// drizzle-kit/tests/postgres/pg-sequences.test.ts:413
#[tokio::test]
async fn basic_sequence_change_name_and_fields() {
    assert_eq!(
        migrate_with_renames(
            &only(all_fields("my_seq")),
            &only(all_fields("my_seq2").increment(4)),
            &[Rename::sequence("public.my_seq", "public.my_seq2")],
        )
        .await,
        [
            "ALTER SEQUENCE \"my_seq\" RENAME TO \"my_seq2\";",
            "ALTER SEQUENCE \"my_seq2\" INCREMENT BY 4 MINVALUE 100 MAXVALUE 10000 START WITH 100 CACHE 10 CYCLE;",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-sequences.test.ts:450
#[tokio::test]
async fn add_basic_sequences() {
    let schema = only(from_100("my_seq"));
    assert_eq!(migrate(&schema, &schema).await, Vec::<String>::new());
}
