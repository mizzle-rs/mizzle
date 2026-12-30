//! The cases of Drizzle's `drizzle-kit/tests/postgres/pg-enums.test.ts` that change the
//! labels of an enum. Drizzle lists an enum on its own. Here it follows from the columns
//! that use it, so a case without a table gets one.

mod migration;

use migration::{migrate, migrate_rows_with_renames};
use mizzle::prelude::*;
use mizzle::{IntoSchemaTable, Schema};
use mizzle_kit::Rename;
use uuid::Uuid;

/// Rust enums that are one Postgres enum, each with other labels.
macro_rules! enums {
    ($(#[$pg_enum:meta] $name:ident { $($label:ident),* })*) => {
        $(
            #[derive(Clone, IntoValue, FromValue)]
            #[$pg_enum]
            enum $name { $($label),* }
        )*
    };
}

/// The same table with a column of another type or default in each struct.
macro_rules! tables_with_column {
    (
        #[$table:meta]
        $($ident:ident, $struct:ident: $(#[$column:meta])? $type:ty;)*
    ) => {
        $(
            #[derive(Table)]
            #[$table]
            #[table(ident = $ident)]
            struct $struct {
                $(#[$column])?
                column: Option<$type>,
            }
        )*
    };
}

enums! {
    #[pg_enum(name = "enum")] One { Value1 }
    #[pg_enum(name = "enum")] OneTwo { Value1, Value2 }
    #[pg_enum(name = "enum")] OneThree { Value1, Value3 }
    #[pg_enum(name = "enum")] OneTwoThree { Value1, Value2, Value3 }
    #[pg_enum(name = "enum")] OneThreeTwo { Value1, Value3, Value2 }
    #[pg_enum(schema = "folder", name = "enum")] FolderOne { Value1 }
    #[pg_enum(schema = "folder", name = "enum")] FolderOneTwo { Value1, Value2 }
    #[pg_enum(schema = "new_schema", name = "enum")] SchemaOneTwoThree { Value1, Value2, Value3 }
    #[pg_enum(schema = "new_schema", name = "enum")] SchemaOneThreeTwo { Value1, Value3, Value2 }
}

tables_with_column! {
    #[table(name = "table")]
    one, WithOne: One;
    one_two, WithOneTwo: OneTwo;
    one_three, WithOneThree: OneThree;
    one_two_three, WithOneTwoThree: OneTwoThree;
    one_three_two, WithOneThreeTwo: OneThreeTwo;
    folder_one, WithFolderOne: FolderOne;
    folder_one_two, WithFolderOneTwo: FolderOneTwo;

    before_with_default, BeforeWithDefault:
        #[column(default = Some(OneTwoThree::Value2))] OneTwoThree;
    before_with_default_1, BeforeWithDefault1:
        #[column(default = Some(OneTwoThree::Value1))] OneTwoThree;
    dropped_with_default_1, DroppedWithDefault1:
        #[column(default = Some(OneThree::Value1))] OneThree;
    shuffled_with_default, ShuffledWithDefault:
        #[column(default = Some(OneThreeTwo::Value2))] OneThreeTwo;

    array_before, ArrayBefore: Vec<OneTwoThree>;
    array_before_with_default, ArrayBeforeWithDefault:
        #[column(default = Some(vec![OneTwoThree::Value2]))] Vec<OneTwoThree>;
    array_shuffled, ArrayShuffled: Vec<OneThreeTwo>;
    array_shuffled_with_default, ArrayShuffledWithDefault:
        #[column(default = Some(vec![OneThreeTwo::Value2]))] Vec<OneThreeTwo>;
    array_shuffled_with_default_3, ArrayShuffledWithDefault3:
        #[column(default = Some(vec![OneThreeTwo::Value3]))] Vec<OneThreeTwo>;

    nested_before, NestedBefore: Vec<Vec<OneTwoThree>>;
    nested_before_with_default, NestedBeforeWithDefault:
        #[column(default = Some(vec![vec![OneTwoThree::Value2]]))] Vec<Vec<OneTwoThree>>;
    nested_shuffled, NestedShuffled: Vec<Vec<OneThreeTwo>>;
    nested_shuffled_with_default, NestedShuffledWithDefault:
        #[column(default = Some(vec![vec![OneThreeTwo::Value2]]))] Vec<Vec<OneThreeTwo>>;

    schema_enum_before, SchemaEnumBefore:
        #[column(default = Some(SchemaOneTwoThree::Value2))] SchemaOneTwoThree;
    schema_enum_shuffled, SchemaEnumShuffled:
        #[column(default = Some(SchemaOneThreeTwo::Value2))] SchemaOneThreeTwo;
}

tables_with_column! {
    #[table(schema = "new_schema", name = "table")]
    schema_table_before, SchemaTableBefore: OneTwoThree;
    schema_table_dropped, SchemaTableDropped: OneThree;
    schema_table_shuffled, SchemaTableShuffled: OneThreeTwo;

    schema_array_before, SchemaArrayBefore: Vec<SchemaOneTwoThree>;
    schema_array_shuffled, SchemaArrayShuffled: Vec<SchemaOneThreeTwo>;
    schema_array_before_with_default, SchemaArrayBeforeWithDefault:
        #[column(default = Some(vec![SchemaOneTwoThree::Value2]))] Vec<SchemaOneTwoThree>;
    schema_array_shuffled_with_default, SchemaArrayShuffledWithDefault:
        #[column(default = Some(vec![SchemaOneThreeTwo::Value2]))] Vec<SchemaOneThreeTwo>;
}

/// The statements that change the table from `from` to `to`, after Postgres ran them.
async fn change(from: impl IntoSchemaTable, to: impl IntoSchemaTable) -> Vec<String> {
    migrate(&Schema::new().table(from), &Schema::new().table(to)).await
}

/// `ALTER TABLE "table" ALTER COLUMN "column" ..`
fn alter(action: &str) -> String {
    format!("ALTER TABLE \"table\" ALTER COLUMN \"column\" {action};")
}

/// [`alter`] for the table in `new_schema`.
fn alter_in_schema(action: &str) -> String {
    format!("ALTER TABLE \"new_schema\".\"table\" ALTER COLUMN \"column\" {action};")
}

/// The statements that replace `"enum"`, whose new labels are 1, 3 and 2.
fn shuffle(name: &str) -> [String; 2] {
    [
        format!("DROP TYPE {name};"),
        format!("CREATE TYPE {name} AS ENUM('value1', 'value3', 'value2');"),
    ]
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:165
#[tokio::test]
async fn enums_7() {
    assert_eq!(
        change(one, one_two).await,
        [r#"ALTER TYPE "enum" ADD VALUE 'value2';"#]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:189
#[tokio::test]
async fn enums_8() {
    assert_eq!(
        change(one, one_two_three).await,
        [
            r#"ALTER TYPE "enum" ADD VALUE 'value2';"#,
            r#"ALTER TYPE "enum" ADD VALUE 'value3';"#,
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:214
#[tokio::test]
async fn enums_9() {
    assert_eq!(
        change(one_three, one_two_three).await,
        [r#"ALTER TYPE "enum" ADD VALUE 'value2' BEFORE 'value3';"#]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:236
#[tokio::test]
async fn enums_10() {
    assert_eq!(
        change(folder_one, folder_one_two).await,
        [r#"ALTER TYPE "folder"."enum" ADD VALUE 'value2';"#]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:775
#[tokio::test]
async fn drop_enum_values() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "enum_users_customer_and_ship_to_settings_roles")]
    enum Before {
        #[mizzle(label = "addedToTop")]
        AddedToTop,
        #[mizzle(label = "custAll")]
        CustAll,
        #[mizzle(label = "addedToMiddle")]
        AddedToMiddle,
        #[mizzle(label = "custMgf")]
        CustMgf,
        #[mizzle(label = "custApprover")]
        CustApprover,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "enum_users_customer_and_ship_to_settings_roles")]
    enum After {
        #[mizzle(label = "addedToTop")]
        AddedToTop,
        #[mizzle(label = "custAll")]
        CustAll,
        #[mizzle(label = "custApprover")]
        CustApprover,
    }
    macro_rules! enum_table {
        ($($ident:ident, $struct:ident, $type:ty, $($schema:literal)?;)*) => {
            $(
                #[derive(Table)]
                #[table($(schema = $schema,)? name = "enum_table", ident = $ident)]
                struct $struct {
                    id: Option<$type>,
                }
            )*
        };
    }
    enum_table! {
        before, TableBefore, Before,;
        after, TableAfter, After,;
        before_in_schema, SchemaTableBefore, Before, "mySchema";
        after_in_schema, SchemaTableAfter, After, "mySchema";
    }

    assert_eq!(
        migrate(
            &Schema::new().table(before).table(before_in_schema),
            &Schema::new().table(after).table(after_in_schema)
        )
        .await,
        [
            r#"ALTER TABLE "enum_table" ALTER COLUMN "id" SET DATA TYPE text;"#,
            r#"ALTER TABLE "mySchema"."enum_table" ALTER COLUMN "id" SET DATA TYPE text;"#,
            r#"DROP TYPE "enum_users_customer_and_ship_to_settings_roles";"#,
            r#"CREATE TYPE "enum_users_customer_and_ship_to_settings_roles" AS ENUM('addedToTop', 'custAll', 'custApprover');"#,
            r#"ALTER TABLE "enum_table" ALTER COLUMN "id" SET DATA TYPE "enum_users_customer_and_ship_to_settings_roles" USING "id"::"enum_users_customer_and_ship_to_settings_roles";"#,
            r#"ALTER TABLE "mySchema"."enum_table" ALTER COLUMN "id" SET DATA TYPE "enum_users_customer_and_ship_to_settings_roles" USING "id"::"enum_users_customer_and_ship_to_settings_roles";"#,
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:882, and :747, which has no table
#[tokio::test]
async fn drop_enum_value_enum_is_columns_data_type() {
    assert_eq!(
        migrate(
            &Schema::new()
                .table(one_two_three)
                .table(schema_table_before),
            &Schema::new().table(one_three).table(schema_table_dropped)
        )
        .await,
        [
            alter("SET DATA TYPE text"),
            alter_in_schema("SET DATA TYPE text"),
            r#"DROP TYPE "enum";"#.to_owned(),
            r#"CREATE TYPE "enum" AS ENUM('value1', 'value3');"#.to_owned(),
            alter(r#"SET DATA TYPE "enum" USING "column"::"enum""#),
            alter_in_schema(r#"SET DATA TYPE "enum" USING "column"::"enum""#),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:938
#[tokio::test]
async fn shuffle_enum_values() {
    let [drop, create] = shuffle(r#""enum""#);
    assert_eq!(
        migrate(
            &Schema::new()
                .table(one_two_three)
                .table(schema_table_before),
            &Schema::new()
                .table(one_three_two)
                .table(schema_table_shuffled)
        )
        .await,
        [
            alter("SET DATA TYPE text"),
            alter_in_schema("SET DATA TYPE text"),
            drop,
            create,
            alter(r#"SET DATA TYPE "enum" USING "column"::"enum""#),
            alter_in_schema(r#"SET DATA TYPE "enum" USING "column"::"enum""#),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:990 and :1118, which have the same tables
#[tokio::test]
async fn column_is_enum_type_with_default_value_shuffle_enum() {
    let [drop, create] = shuffle(r#""enum""#);
    assert_eq!(
        change(before_with_default, shuffled_with_default).await,
        [
            alter("SET DATA TYPE text"),
            alter("DROP DEFAULT"),
            drop,
            create,
            alter(r#"SET DATA TYPE "enum" USING "column"::"enum""#),
            alter(r#"SET DEFAULT 'value2'::"enum""#),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:1026
#[tokio::test]
async fn drop_enum_value_column_of_enum_type_drop_default() {
    assert_eq!(
        change(before_with_default, one_three).await,
        [
            alter("SET DATA TYPE text"),
            alter("DROP DEFAULT"),
            r#"DROP TYPE "enum";"#.to_owned(),
            r#"CREATE TYPE "enum" AS ENUM('value1', 'value3');"#.to_owned(),
            alter(r#"SET DATA TYPE "enum" USING "column"::"enum""#),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:1060
#[tokio::test]
async fn drop_enum_value_column_of_enum_type_with_default() {
    assert_eq!(
        change(before_with_default_1, dropped_with_default_1).await,
        [
            alter("SET DATA TYPE text"),
            alter("DROP DEFAULT"),
            r#"DROP TYPE "enum";"#.to_owned(),
            r#"CREATE TYPE "enum" AS ENUM('value1', 'value3');"#.to_owned(),
            alter(r#"SET DATA TYPE "enum" USING "column"::"enum""#),
            alter(r#"SET DEFAULT 'value1'::"enum""#),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:1157
#[tokio::test]
async fn column_is_array_enum_type_with_default_value_shuffle_enum() {
    let [drop, create] = shuffle(r#""enum""#);
    assert_eq!(
        change(array_before_with_default, array_shuffled_with_default_3).await,
        [
            alter("SET DATA TYPE text[]"),
            alter("DROP DEFAULT"),
            drop,
            create,
            alter(r#"SET DATA TYPE "enum"[] USING "column"::"enum"[]"#),
            alter(r#"SET DEFAULT '{value3}'::"enum"[]"#),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:1196
#[tokio::test]
async fn column_is_array_enum_with_custom_size_type_with_default_value_shuffle_enum() {
    let [drop, create] = shuffle(r#""enum""#);
    assert_eq!(
        change(array_before_with_default, array_shuffled_with_default).await,
        [
            alter("SET DATA TYPE text[]"),
            alter("DROP DEFAULT"),
            drop,
            create,
            alter(r#"SET DATA TYPE "enum"[] USING "column"::"enum"[]"#),
            alter(r#"SET DEFAULT '{value2}'::"enum"[]"#),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:1235
#[tokio::test]
async fn column_is_array_enum_with_custom_size_type_shuffle_enum() {
    let [drop, create] = shuffle(r#""enum""#);
    assert_eq!(
        change(array_before, array_shuffled).await,
        [
            alter("SET DATA TYPE text[]"),
            drop,
            create,
            alter(r#"SET DATA TYPE "enum"[] USING "column"::"enum"[]"#),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:1272
#[tokio::test]
async fn column_is_array_of_enum_with_multiple_dimensions_shuffle_enum() {
    let [drop, create] = shuffle(r#""enum""#);
    assert_eq!(
        change(nested_before, nested_shuffled).await,
        [
            alter("SET DATA TYPE text[][]"),
            drop,
            create,
            alter(r#"SET DATA TYPE "enum"[][] USING "column"::"enum"[][]"#),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:1309
#[tokio::test]
async fn column_is_array_of_enum_with_multiple_dimensions_with_default_value_shuffle_enum() {
    let [drop, create] = shuffle(r#""enum""#);
    assert_eq!(
        change(nested_before_with_default, nested_shuffled_with_default).await,
        [
            alter("SET DATA TYPE text[][]"),
            alter("DROP DEFAULT"),
            drop,
            create,
            alter(r#"SET DATA TYPE "enum"[][] USING "column"::"enum"[][]"#),
            alter(r#"SET DEFAULT '{{value2}}'::"enum"[]"#),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:1348
#[tokio::test]
async fn column_is_enum_type_with_default_value_custom_schema_shuffle_enum() {
    let [drop, create] = shuffle(r#""new_schema"."enum""#);
    assert_eq!(
        change(schema_enum_before, schema_enum_shuffled).await,
        [
            alter("SET DATA TYPE text"),
            alter("DROP DEFAULT"),
            drop,
            create,
            alter(r#"SET DATA TYPE "new_schema"."enum" USING "column"::"new_schema"."enum""#),
            alter(r#"SET DEFAULT 'value2'::"new_schema"."enum""#),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:1390 and :1430, which have the same tables
#[tokio::test]
async fn column_is_array_enum_type_with_default_value_custom_schema_shuffle_enum() {
    let [drop, create] = shuffle(r#""new_schema"."enum""#);
    let (from, to) = (
        schema_array_before_with_default,
        schema_array_shuffled_with_default,
    );
    assert_eq!(
        change(from, to).await,
        [
            alter_in_schema("SET DATA TYPE text[]"),
            alter_in_schema("DROP DEFAULT"),
            drop,
            create,
            alter_in_schema(
                r#"SET DATA TYPE "new_schema"."enum"[] USING "column"::"new_schema"."enum"[]"#
            ),
            alter_in_schema(r#"SET DEFAULT '{value2}'::"new_schema"."enum"[]"#),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:1470
#[tokio::test]
async fn column_is_array_enum_type_with_custom_size_custom_schema_shuffle_enum() {
    let [drop, create] = shuffle(r#""new_schema"."enum""#);
    assert_eq!(
        change(schema_array_before, schema_array_shuffled).await,
        [
            alter_in_schema("SET DATA TYPE text[]"),
            drop,
            create,
            alter_in_schema(
                r#"SET DATA TYPE "new_schema"."enum"[] USING "column"::"new_schema"."enum"[]"#
            ),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:2334
// The table `other` keeps the enum in the database, where Drizzle lists it on its own.
#[tokio::test]
async fn check_filtering_json_statements() {
    enums! {
        #[pg_enum(name = "enum1")] Before { Value1, Value3 }
        #[pg_enum(name = "enum1")] After { Value3, Value1, Value2 }
    }
    tables_with_column! {
        #[table(name = "other")]
        other_before, OtherBefore: Before;
        other_after, OtherAfter: After;
    }
    tables_with_column! {
        #[table(name = "table")]
        varchar_column, VarcharColumn:
            #[column(sql_type = "varchar", default = Some("value3".to_owned()))] String;
        enum_column, EnumColumn: #[column(default = Some(After::Value2))] After;
    }

    assert_eq!(
        migrate(
            &Schema::new().table(other_before).table(varchar_column),
            &Schema::new().table(other_after).table(enum_column)
        )
        .await,
        [
            r#"ALTER TABLE "other" ALTER COLUMN "column" SET DATA TYPE text;"#.to_owned(),
            r#"DROP TYPE "enum1";"#.to_owned(),
            r#"CREATE TYPE "enum1" AS ENUM('value3', 'value1', 'value2');"#.to_owned(),
            r#"ALTER TABLE "other" ALTER COLUMN "column" SET DATA TYPE "enum1" USING "column"::"enum1";"#
                .to_owned(),
            alter("DROP DEFAULT"),
            alter(r#"SET DATA TYPE "enum1" USING "column"::"enum1""#),
            alter(r#"SET DEFAULT 'value2'::"enum1""#),
        ]
    );
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:2405
#[tokio::test]
async fn enums_ordering() {
    enums! {
        #[pg_enum(name = "settings")] Settings1 { All, Admin }
        #[pg_enum(name = "settings")] Settings3 { New, All, Admin }
        #[pg_enum(name = "settings")] Settings4 { New, All, New2, Admin }
    }
    tables_with_column! {
        #[table(name = "table")]
        schema1, Schema1: Settings1;
        schema3, Schema3: Settings3;
        schema4, Schema4: Settings4;
    }

    let mut history = migration::History::start(&Schema::new().table(schema1));
    assert_eq!(
        history.next(&Schema::new().table(schema3), &[]),
        [r#"ALTER TYPE "settings" ADD VALUE 'new' BEFORE 'all';"#]
    );
    assert_eq!(
        history.next(&Schema::new().table(schema4), &[]),
        [r#"ALTER TYPE "settings" ADD VALUE 'new2' BEFORE 'admin';"#]
    );
    history.run().await;
}

// drizzle-kit/tests/postgres/pg-enums.test.ts:2541
// Drizzle skips it, because it would have to guess the renames.
#[tokio::test]
async fn alter_enum_values_enum_value_is_column_default_table_with_data() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "app_status")]
    enum AppStatus1 {
        #[mizzle(label = "PENDING")]
        Pending,
        #[mizzle(label = "ACTIVE")]
        Active,
        #[mizzle(label = "INACTIVE")]
        Inactive,
        #[mizzle(label = "BANNED")]
        Banned,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "app_status")]
    enum AppStatus2 {
        #[mizzle(label = "IN_REVIEW")]
        InReview,
        #[mizzle(label = "ACTIVE")]
        Active,
        #[mizzle(label = "PAUSED")]
        Paused,
        #[mizzle(label = "BANNED")]
        Banned,
    }
    #[derive(Table)]
    #[table(name = "users", ident = table1)]
    struct User1 {
        #[column(primary_key, default = sql!("gen_random_uuid()"))]
        id: Uuid,
        #[column(default = AppStatus1::Pending)]
        app_status: AppStatus1,
        app_status_notes: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "users", ident = table2)]
    struct User2 {
        #[column(primary_key, default = sql!("gen_random_uuid()"))]
        id: Uuid,
        #[column(default = AppStatus2::InReview)]
        app_status: AppStatus2,
        app_status_notes: Option<String>,
    }

    let (statements, rows) = migrate_rows_with_renames(
        &Schema::new().table(table1),
        &Schema::new().table(table2),
        &[
            Rename::label("public.app_status.PENDING", "IN_REVIEW"),
            Rename::label("public.app_status.INACTIVE", "PAUSED"),
        ],
        r#"insert into "users"("app_status") values ('PENDING'), ('PENDING')"#,
        r#"insert into "users" default values; select "app_status" from "users""#,
    )
    .await;

    assert_eq!(
        statements,
        [
            r#"ALTER TYPE "app_status" RENAME VALUE 'PENDING' TO 'IN_REVIEW';"#,
            r#"ALTER TYPE "app_status" RENAME VALUE 'INACTIVE' TO 'PAUSED';"#,
        ]
    );
    // The third one took the default of the column.
    assert_eq!(rows, ["IN_REVIEW", "IN_REVIEW", "IN_REVIEW"]);
}
