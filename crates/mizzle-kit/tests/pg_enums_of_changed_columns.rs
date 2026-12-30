//! The cases of Drizzle's `drizzle-kit/tests/postgres/pg-enums.test.ts` that change the
//! type or the default of a column. Those between two types that are not enums are at the
//! end.

mod migration;

use migration::{migrate, migrate_rows};
use mizzle::prelude::*;
use mizzle::{IntoSchemaTable, Schema};

/// `pgEnum('enum', ['value1', 'value2', 'value3'])`. In Drizzle some cases leave out one of
/// the labels.
#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "enum")]
enum Enum {
    Value1,
    Value2,
    Value3,
}

/// Keeps the enum in the database, where Drizzle lists it on its own.
#[derive(Table)]
#[table(name = "other")]
struct Other {
    column: Option<Enum>,
}

/// The same table with a column of another type or default in each struct.
macro_rules! table_with_column {
    ($($ident:ident, $struct:ident: $(#[$column:meta])? $type:ty;)*) => {
        $(
            #[derive(Table)]
            #[table(name = "table", ident = $ident)]
            struct $struct {
                $(#[$column])?
                column: Option<$type>,
            }
        )*
    };
}

table_with_column! {
    varchar_column, VarcharColumn: #[column(sql_type = "varchar")] String;
    varchar_column_with_default, VarcharColumnWithDefault:
        #[column(sql_type = "varchar", default = Some("value2".to_owned()))] String;
    varchar_array, VarcharArray: #[column(sql_type = "varchar[]")] Vec<String>;
    varchar_array_with_default, VarcharArrayWithDefault:
        #[column(sql_type = "varchar[]", default = Some(vec!["value2".to_owned()]))] Vec<String>;
    text_column_with_default, TextColumnWithDefault:
        #[column(default = Some("value1".to_owned()))] String;
    enum_column, EnumColumn: Enum;
    enum_column_with_default, EnumColumnWithDefault:
        #[column(default = Some(Enum::Value3))] Enum;
    enum_column_with_default_1, EnumColumnWithDefault1:
        #[column(default = Some(Enum::Value1))] Enum;
    enum_array, EnumArray: Vec<Enum>;
    enum_array_with_default, EnumArrayWithDefault:
        #[column(default = Some(vec![Enum::Value3]))] Vec<Enum>;
    enum_array_with_default_2, EnumArrayWithDefault2:
        #[column(default = Some(vec![Enum::Value2]))] Vec<Enum>;
}

/// The statements that change `table` from `from` to `to`, after Postgres ran them.
async fn change(from: impl IntoSchemaTable, to: impl IntoSchemaTable) -> Vec<String> {
    let from = Schema::new().table(other).table(from);
    let to = Schema::new().table(other).table(to);
    migrate(&from, &to).await
}

const DROP_DEFAULT: &str = "ALTER TABLE \"table\" ALTER COLUMN \"column\" DROP DEFAULT;";

/// `ALTER TABLE "table" ALTER COLUMN "column" ..`
fn alter(action: &str) -> String {
    format!("ALTER TABLE \"table\" ALTER COLUMN \"column\" {action};")
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:1508
#[tokio::test]
async fn column_is_enum_type_without_default_value_add_default_to_column() {
    assert_eq!(
        change(enum_column, enum_column_with_default).await,
        [alter(r#"SET DEFAULT 'value3'::"enum""#),]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:1542 and :1677, which have the same tables
#[tokio::test]
async fn change_data_type_from_standard_type_to_enum() {
    assert_eq!(
        change(varchar_column, enum_column).await,
        [alter(r#"SET DATA TYPE "enum" USING "column"::"enum""#),]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:1575
#[tokio::test]
async fn change_data_type_from_standard_type_to_enum_column_has_default() {
    assert_eq!(
        change(varchar_column_with_default, enum_column_with_default).await,
        [
            DROP_DEFAULT.to_owned(),
            alter(r#"SET DATA TYPE "enum" USING "column"::"enum""#),
            alter(r#"SET DEFAULT 'value3'::"enum""#),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:1609
#[tokio::test]
async fn change_data_type_from_standard_type_to_enum_set_default() {
    assert_eq!(
        change(varchar_column, enum_column_with_default_1).await,
        [
            alter(r#"SET DATA TYPE "enum" USING "column"::"enum""#),
            alter(r#"SET DEFAULT 'value1'::"enum""#),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:1643
#[tokio::test]
async fn change_data_type_from_standard_type_to_enum_altered_column_has_no_default() {
    assert_eq!(
        change(varchar_column_with_default, enum_column).await,
        [
            DROP_DEFAULT.to_owned(),
            alter(r#"SET DATA TYPE "enum" USING "column"::"enum""#),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:1711 and :1779, which have the same tables
#[tokio::test]
async fn change_data_type_from_array_standard_type_to_array_enum_column_has_default() {
    assert_eq!(
        change(varchar_array_with_default, enum_array_with_default).await,
        [
            DROP_DEFAULT.to_owned(),
            alter(r#"SET DATA TYPE "enum"[] USING "column"::"enum"[]"#),
            alter(r#"SET DEFAULT '{value3}'::"enum"[]"#),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:1746 and :1811, which have the same tables
#[tokio::test]
async fn change_data_type_from_array_standard_type_to_array_enum_column_without_default() {
    assert_eq!(
        change(varchar_array, enum_array).await,
        [alter(r#"SET DATA TYPE "enum"[] USING "column"::"enum"[]"#),]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:1844
#[tokio::test]
async fn change_data_type_from_enum_type_to_standard_type() {
    assert_eq!(
        change(enum_column, varchar_column).await,
        [alter(r#"SET DATA TYPE varchar USING "column"::varchar"#),]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:1877
#[tokio::test]
async fn change_data_type_from_enum_type_to_standard_type_column_has_default() {
    assert_eq!(
        change(enum_column_with_default, varchar_column_with_default).await,
        [
            DROP_DEFAULT.to_owned(),
            alter(r#"SET DATA TYPE varchar USING "column"::varchar"#),
            alter(r#"SET DEFAULT 'value2'"#),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:1912 and :1945, which have the same tables
#[tokio::test]
async fn change_data_type_from_array_enum_type_to_array_standard_type() {
    assert_eq!(
        change(enum_array, varchar_array).await,
        [alter(
            r#"SET DATA TYPE varchar[] USING "column"::varchar[]"#
        ),]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:1978 and :2013, which have the same tables
#[tokio::test]
async fn change_data_type_from_array_enum_type_to_array_standard_type_column_has_default() {
    assert_eq!(
        change(enum_array_with_default_2, varchar_array_with_default).await,
        [
            DROP_DEFAULT.to_owned(),
            alter(r#"SET DATA TYPE varchar[] USING "column"::varchar[]"#),
            alter(r#"SET DEFAULT '{value2}'::varchar[]"#),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:848
#[tokio::test]
async fn drop_enum() {
    assert_eq!(
        migrate(
            &Schema::new().table(enum_column_with_default_1),
            &Schema::new().table(text_column_with_default)
        )
        .await,
        [
            DROP_DEFAULT.to_owned(),
            alter(r#"SET DATA TYPE text USING "column"::text"#),
            alter("SET DEFAULT 'value1'"),
            "DROP TYPE \"enum\";".to_owned(),
        ]
    );
}

/// `pgEnum('enum2', ['value1', 'value3'])`
#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "enum2")]
enum Enum2 {
    Value1,
    Value3,
}

#[derive(Table)]
#[table(name = "other2")]
struct Other2 {
    column: Option<Enum2>,
}

table_with_column! {
    enum2_column, Enum2Column: Enum2;
    enum2_column_with_default, Enum2ColumnWithDefault:
        #[column(default = Some(Enum2::Value3))] Enum2;
    enum2_column_with_default_1, Enum2ColumnWithDefault1:
        #[column(default = Some(Enum2::Value1))] Enum2;
    enum2_array, Enum2Array: Vec<Enum2>;
}

/// As [`change`], with both enums in the database.
async fn change_to_enum2(from: impl IntoSchemaTable, to: impl IntoSchemaTable) -> Vec<String> {
    let others = || Schema::new().table(other).table(other2);
    migrate(&others().table(from), &others().table(to)).await
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:2223
#[tokio::test]
async fn change_data_type_from_one_enum_to_other() {
    assert_eq!(
        change_to_enum2(enum_column, enum2_column).await,
        [alter(
            r#"SET DATA TYPE "enum2" USING "column"::text::"enum2""#
        )]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:2259
#[tokio::test]
async fn change_data_type_from_one_enum_to_other_column_has_default() {
    assert_eq!(
        change_to_enum2(enum_column_with_default, enum2_column_with_default).await,
        [
            DROP_DEFAULT.to_owned(),
            alter(r#"SET DATA TYPE "enum2" USING "column"::text::"enum2""#),
            alter(r#"SET DEFAULT 'value3'::"enum2""#),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:2297
#[tokio::test]
async fn change_data_type_from_one_enum_to_other_changed_defaults() {
    assert_eq!(
        change_to_enum2(enum_column_with_default, enum2_column_with_default_1).await,
        [
            DROP_DEFAULT.to_owned(),
            alter(r#"SET DATA TYPE "enum2" USING "column"::text::"enum2""#),
            alter(r#"SET DEFAULT 'value1'::"enum2""#),
        ]
    );
}

#[tokio::test]
async fn an_array_of_one_enum_becomes_an_array_of_another_one() {
    let (statements, rows) = migrate_rows(
        &Schema::new().table(enum_array),
        &Schema::new().table(enum2_array),
        "insert into \"table\" values ('{value1,value3}')",
        "select \"column\" from \"table\"",
    )
    .await;

    assert_eq!(
        statements,
        [
            "CREATE TYPE \"enum2\" AS ENUM('value1', 'value3');".to_owned(),
            alter(r#"SET DATA TYPE "enum2"[] USING "column"::text::"enum2"[]"#),
            "DROP TYPE \"enum\";".to_owned(),
        ]
    );
    assert_eq!(rows, ["{value1,value3}"]);
}

/// `schema.enum('enum1', ['value1', 'value2'])`, whose schema is that of the enum before.
#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(schema = "enum_schema", name = "enum")]
enum SchemaEnum {
    Value1,
    Value2,
    Value3,
}

table_with_column! {
    schema_enum_column, SchemaEnumColumn:
        #[column(default = Some(SchemaEnum::Value1))] SchemaEnum;
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:481
#[tokio::test]
async fn a_column_that_switches_to_a_new_enum_with_the_same_name_in_another_schema() {
    let (statements, rows) = migrate_rows(
        &Schema::new().table(enum_column_with_default_1),
        &Schema::new().table(schema_enum_column),
        "insert into \"table\" values ('value2')",
        "select \"column\" from \"table\"",
    )
    .await;

    assert_eq!(
        statements,
        [
            "CREATE SCHEMA \"enum_schema\";\n".to_owned(),
            "CREATE TYPE \"enum_schema\".\"enum\" AS ENUM('value1', 'value2', 'value3');"
                .to_owned(),
            DROP_DEFAULT.to_owned(),
            alter(
                r#"SET DATA TYPE "enum_schema"."enum" USING "column"::text::"enum_schema"."enum""#
            ),
            alter(r#"SET DEFAULT 'value1'::"enum_schema"."enum""#),
            "DROP TYPE \"enum\";".to_owned(),
        ]
    );
    assert_eq!(rows, ["value2"]);
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:2048
#[tokio::test]
async fn change_data_type_from_standard_type_to_standard_type() {
    #[derive(Table)]
    #[table(name = "table", ident = from)]
    struct From {
        #[column(sql_type = "varchar")]
        column: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "table", ident = to)]
    struct To {
        column: Option<String>,
    }

    assert_eq!(
        migrate(&Schema::new().table(from), &Schema::new().table(to)).await,
        [
            "ALTER TABLE \"table\" ALTER COLUMN \"column\" SET DATA TYPE text USING \"column\"::text;"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:2077
#[tokio::test]
async fn change_data_type_from_standard_type_to_standard_type_column_has_default() {
    #[derive(Table)]
    #[table(name = "table", ident = from)]
    struct From {
        #[column(sql_type = "varchar", default = Some("value3".to_owned()))]
        column: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "table", ident = to)]
    struct To {
        #[column(default = Some("value2".to_owned()))]
        column: Option<String>,
    }

    assert_eq!(
        migrate(&Schema::new().table(from), &Schema::new().table(to)).await,
        [
            "ALTER TABLE \"table\" ALTER COLUMN \"column\" SET DATA TYPE text USING \"column\"::text;",
            "ALTER TABLE \"table\" ALTER COLUMN \"column\" SET DEFAULT 'value2';",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:2107 and :2136, which have the same tables
#[tokio::test]
async fn change_data_type_from_standard_type_to_standard_type_columns_are_arrays() {
    #[derive(Table)]
    #[table(name = "table", ident = from)]
    struct From {
        #[column(sql_type = "varchar[]")]
        column: Option<Vec<String>>,
    }
    #[derive(Table)]
    #[table(name = "table", ident = to)]
    struct To {
        column: Option<Vec<String>>,
    }

    assert_eq!(
        migrate(&Schema::new().table(from), &Schema::new().table(to)).await,
        [
            "ALTER TABLE \"table\" ALTER COLUMN \"column\" SET DATA TYPE text[] USING \"column\"::text[];"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:2165 and :2194, which have the same tables
#[tokio::test]
async fn change_data_type_from_standard_type_to_standard_type_columns_are_arrays_with_default() {
    #[derive(Table)]
    #[table(name = "table", ident = from)]
    struct From {
        #[column(sql_type = "varchar[]", default = Some(vec!["hello".to_owned()]))]
        column: Option<Vec<String>>,
    }
    #[derive(Table)]
    #[table(name = "table", ident = to)]
    struct To {
        #[column(default = Some(vec!["hello".to_owned()]))]
        column: Option<Vec<String>>,
    }

    assert_eq!(
        migrate(&Schema::new().table(from), &Schema::new().table(to)).await,
        [
            "ALTER TABLE \"table\" ALTER COLUMN \"column\" SET DATA TYPE text[] USING \"column\"::text[];"
        ]
    );
}
