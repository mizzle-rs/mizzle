//! The labels of an enum as a list, Drizzle's `enumValues`, and the Postgres enum that
//! `#[pg_enum(..)]` names.

use mizzle::prelude::*;
use mizzle::{Column, PgEnum, SqlType};

/// Stored in a `text`, `char` or `varchar` column, Drizzle's `text({ enum: [..] })`.
#[derive(Clone, IntoValue, FromValue)]
enum TextLetter {
    A,
    B,
    C,
}

/// Drizzle's `pgEnum('test', ['a', 'b', 'c'])`.
#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "test")]
enum Letter {
    A,
    B,
    C,
}

/// Drizzle's `pgSchema('test').enum('test', ['a', 'b', 'c'])`.
#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(schema = "test", name = "test")]
enum SchemaLetter {
    A,
    B,
    C,
}

/// `column.enumValues`
fn labels<T, V: IntoValue, K>(_column: Column<T, V, K>) -> &'static [&'static str] {
    V::LABELS
}

const NO_LABELS: [&str; 0] = [];

// drizzle-orm/type-tests/pg/tables.ts:629 to :641. The Rust type has the labels, so the two
// ways of Drizzle to write the list, with and without `as const`, are one column here.
#[test]
fn a_column_of_an_enum_has_its_labels() {
    #[derive(Table)]
    #[table(name = "test")]
    struct Test {
        #[column(sql_type = "char")]
        char_enum: TextLetter,
        #[column(sql_type = "char")]
        char: String,
        pg_enum: Letter,
        text_enum: TextLetter,
        text: String,
        #[column(sql_type = "varchar")]
        varchar_enum: TextLetter,
        #[column(sql_type = "varchar")]
        varchar: String,
        schema_enum: SchemaLetter,
    }

    assert_eq!(labels(test.char_enum), ["a", "b", "c"]);
    assert_eq!(labels(test.char), NO_LABELS);
    assert_eq!(labels(test.pg_enum), ["a", "b", "c"]);
    assert_eq!(labels(test.text_enum), ["a", "b", "c"]);
    assert_eq!(labels(test.text), NO_LABELS);
    assert_eq!(labels(test.varchar_enum), ["a", "b", "c"]);
    assert_eq!(labels(test.varchar), NO_LABELS);
    assert_eq!(labels(test.schema_enum), ["a", "b", "c"]);
}

// drizzle-orm/type-tests/pg/tables.ts:668 to :680
#[test]
fn a_generated_column_of_an_enum_has_its_labels() {
    #[derive(Table)]
    #[table(name = "test")]
    struct Test {
        #[column(generated = TextLetter::A, sql_type = "char")]
        char_enum: TextLetter,
        #[column(generated = "a", sql_type = "char")]
        char: String,
        #[column(generated = Letter::A)]
        pg_enum: Letter,
        #[column(generated = TextLetter::A)]
        text_enum: TextLetter,
        #[column(generated = "a")]
        text: String,
        #[column(generated = TextLetter::A, sql_type = "varchar")]
        varchar_enum: TextLetter,
        #[column(generated = "a", sql_type = "varchar")]
        varchar: String,
        #[column(generated = SchemaLetter::A)]
        schema_enum: SchemaLetter,
    }

    assert_eq!(labels(test.char_enum), ["a", "b", "c"]);
    assert_eq!(labels(test.char), NO_LABELS);
    assert_eq!(labels(test.pg_enum), ["a", "b", "c"]);
    assert_eq!(labels(test.text_enum), ["a", "b", "c"]);
    assert_eq!(labels(test.text), NO_LABELS);
    assert_eq!(labels(test.varchar_enum), ["a", "b", "c"]);
    assert_eq!(labels(test.varchar), NO_LABELS);
    assert_eq!(labels(test.schema_enum), ["a", "b", "c"]);
}

#[test]
fn labels_follow_the_order_of_the_variants_and_their_attributes() {
    #[derive(IntoValue, FromValue)]
    enum Status {
        InTransit,
        #[mizzle(label = "canceled")]
        Cancelled,
        Arrived,
    }

    assert_eq!(Status::LABELS, ["in_transit", "canceled", "arrived"]);
}

#[test]
fn an_option_an_array_and_a_newtype_have_the_labels_of_the_enum() {
    #[derive(IntoValue, FromValue)]
    struct Favorite(Letter);

    assert_eq!(<Option<Letter>>::LABELS, ["a", "b", "c"]);
    assert_eq!(<Vec<Letter>>::LABELS, ["a", "b", "c"]);
    assert_eq!(Favorite::LABELS, ["a", "b", "c"]);
    assert_eq!(Favorite::SQL_TYPE, Letter::SQL_TYPE);
}

#[test]
fn a_postgres_enum_is_the_sql_type_of_the_column() {
    let letter = PgEnum {
        schema: Some("test"),
        name: "test",
        labels: &["a", "b", "c"],
    };

    assert_eq!(SchemaLetter::SQL_TYPE, Some(SqlType::of_enum(letter)));
    assert_eq!(TextLetter::SQL_TYPE, Some(SqlType::new("text")));
    assert_eq!(
        <Vec<SchemaLetter>>::SQL_TYPE.unwrap().to_string(),
        r#""test"."test"[]"#
    );
    assert_eq!(Letter::SQL_TYPE.unwrap().to_string(), r#""test""#);
}
