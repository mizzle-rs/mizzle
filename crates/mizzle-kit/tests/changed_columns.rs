//! Changed columns where Drizzle has no test, or where its migration fails.

mod migration;

use migration::{migrate, migrate_rows};
use mizzle::prelude::*;
use mizzle::{Schema, define};
use serde_json::{Value as Json, json};

// Postgres cannot convert the default of a text to `jsonb`, and Drizzle leaves it there.
#[tokio::test]
async fn a_default_that_postgres_cannot_convert_is_dropped_before_the_type_changes() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        #[column(default = "{}")]
        settings: String,
        #[column(default = 0)]
        active: i32,
    }
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        #[column(default = json!({}))]
        settings: Json,
        #[column(default = false)]
        active: bool,
    }

    assert_eq!(
        migrate(&Schema::new().table(before), &Schema::new().table(after)).await,
        [
            "ALTER TABLE \"users\" ALTER COLUMN \"settings\" DROP DEFAULT;",
            "ALTER TABLE \"users\" ALTER COLUMN \"settings\" SET DATA TYPE jsonb USING \"settings\"::jsonb;",
            "ALTER TABLE \"users\" ALTER COLUMN \"settings\" SET DEFAULT '{}';",
            "ALTER TABLE \"users\" ALTER COLUMN \"active\" DROP DEFAULT;",
            "ALTER TABLE \"users\" ALTER COLUMN \"active\" SET DATA TYPE boolean USING \"active\"::boolean;",
            "ALTER TABLE \"users\" ALTER COLUMN \"active\" SET DEFAULT false;",
        ]
    );
}

#[tokio::test]
async fn a_default_that_is_gone_is_dropped_once() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        #[column(default = 1)]
        level: i32,
        #[column(default = 1)]
        points: i32,
    }
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        level: i32,
        points: Option<i64>,
    }

    assert_eq!(
        migrate(&Schema::new().table(before), &Schema::new().table(after)).await,
        [
            "ALTER TABLE \"users\" ALTER COLUMN \"level\" DROP DEFAULT;",
            "ALTER TABLE \"users\" ALTER COLUMN \"points\" DROP DEFAULT;",
            "ALTER TABLE \"users\" ALTER COLUMN \"points\" SET DATA TYPE bigint USING \"points\"::bigint;",
            "ALTER TABLE \"users\" ALTER COLUMN \"points\" DROP NOT NULL;",
        ]
    );
}

#[derive(Table)]
#[table(schema = "shop", name = "Orders", ident = numbered)]
struct Numbered {
    #[column(sql_type = "SERIAL")]
    number: i32,
}

#[derive(Table)]
#[table(schema = "shop", name = "Orders", ident = plain)]
struct Plain {
    #[column(default = 7)]
    number: i32,
}

#[tokio::test]
async fn a_serial_that_becomes_an_integer_loses_its_sequence() {
    assert_eq!(
        migrate(&Schema::new().table(numbered), &Schema::new().table(plain)).await,
        [
            "ALTER TABLE \"shop\".\"Orders\" ALTER COLUMN \"number\" DROP DEFAULT;",
            "DROP SEQUENCE \"shop\".\"Orders_number_seq\";",
            "ALTER TABLE \"shop\".\"Orders\" ALTER COLUMN \"number\" SET DATA TYPE integer USING \"number\"::integer;",
            "ALTER TABLE \"shop\".\"Orders\" ALTER COLUMN \"number\" SET DEFAULT 7;",
        ]
    );
}

// Drizzle names the sequence without quotes in `nextval`, so Postgres does not find one
// with a capital letter. It also drops the new default again when there was an old one.
#[tokio::test]
async fn an_integer_with_a_default_that_becomes_a_serial_continues_after_the_highest_number() {
    let (statements, rows) = migrate_rows(
        &Schema::new().table(plain),
        &Schema::new().table(numbered),
        "insert into shop.\"Orders\" values (default), (-3)",
        "insert into shop.\"Orders\" values (default) returning number",
    )
    .await;
    assert_eq!(
        statements,
        [
            "ALTER TABLE \"shop\".\"Orders\" ALTER COLUMN \"number\" DROP DEFAULT;",
            "CREATE SEQUENCE \"shop\".\"Orders_number_seq\";",
            "ALTER TABLE \"shop\".\"Orders\" ALTER COLUMN \"number\" SET DEFAULT nextval('\"shop\".\"Orders_number_seq\"');",
            "ALTER SEQUENCE \"shop\".\"Orders_number_seq\" OWNED BY \"shop\".\"Orders\".\"number\";",
            "ALTER TABLE \"shop\".\"Orders\" ALTER COLUMN \"number\" SET DATA TYPE int USING \"number\"::int;",
            "SELECT setval('\"shop\".\"Orders_number_seq\"', (SELECT GREATEST(MAX(\"number\"), 0) + 1 FROM \"shop\".\"Orders\"), false);",
        ]
    );
    assert_eq!(rows, ["8"]);
}

#[derive(Table)]
#[table(name = "users")]
struct User {
    #[column(primary_key)]
    id: i32,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    user_id: i32,
}

// Only another type is in the way of a foreign key.
#[tokio::test]
async fn a_foreign_key_stays_when_its_columns_get_another_default_or_not_null() {
    #[derive(Table)]
    #[table(name = "users", ident = users_with_default)]
    struct UserWithDefault {
        #[column(primary_key, default = 1)]
        id: i32,
    }
    #[derive(Table)]
    #[table(name = "orders", ident = optional_orders)]
    struct OptionalOrder {
        user_id: Option<i32>,
    }

    let from = Schema::new()
        .table(users)
        .table(define(orders).foreign_key(orders.user_id, users.id));
    let to = Schema::new()
        .table(users_with_default)
        .table(define(optional_orders).foreign_key(optional_orders.user_id, users_with_default.id));
    assert_eq!(
        migrate(&from, &to).await,
        [
            "ALTER TABLE \"users\" ALTER COLUMN \"id\" SET DEFAULT 1;",
            "ALTER TABLE \"orders\" ALTER COLUMN \"user_id\" DROP NOT NULL;",
        ]
    );
}

// The key and the column that it references can have different types in between.
#[tokio::test]
async fn a_foreign_key_is_dropped_when_a_column_of_it_gets_another_type() {
    #[derive(Table)]
    #[table(name = "orders", ident = small_orders)]
    struct SmallOrder {
        #[column(sql_type = "smallint")]
        user_id: i32,
    }

    let from = Schema::new()
        .table(users)
        .table(define(orders).foreign_key(orders.user_id, users.id));
    let to = Schema::new()
        .table(users)
        .table(define(small_orders).foreign_key(small_orders.user_id, users.id));
    assert_eq!(
        migrate(&from, &to).await,
        [
            "ALTER TABLE \"orders\" DROP CONSTRAINT \"orders_user_id_users_id_fkey\";",
            "ALTER TABLE \"orders\" ALTER COLUMN \"user_id\" SET DATA TYPE smallint USING \"user_id\"::smallint;",
            "ALTER TABLE \"orders\" ADD CONSTRAINT \"orders_user_id_users_id_fkey\" FOREIGN KEY (\"user_id\") REFERENCES \"users\"(\"id\");",
        ]
    );
}

// `add primary key` sets `not null` itself.
#[tokio::test]
async fn a_column_that_joins_the_primary_key_gets_only_its_new_type() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        id: Option<i32>,
    }
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        #[column(primary_key)]
        id: i64,
    }

    assert_eq!(
        migrate(&Schema::new().table(before), &Schema::new().table(after)).await,
        [
            "ALTER TABLE \"users\" ADD PRIMARY KEY (\"id\");",
            "ALTER TABLE \"users\" ALTER COLUMN \"id\" SET DATA TYPE bigint USING \"id\"::bigint;",
        ]
    );
}

#[tokio::test]
async fn a_foreign_key_is_dropped_when_a_column_that_it_references_gets_another_type() {
    #[derive(Table)]
    #[table(name = "users", ident = big_users)]
    struct BigUser {
        #[column(primary_key, sql_type = "bigint")]
        id: i32,
    }

    let from = Schema::new()
        .table(users)
        .table(define(orders).foreign_key(orders.user_id, users.id));
    let to = Schema::new()
        .table(big_users)
        .table(define(orders).foreign_key(orders.user_id, big_users.id));
    assert_eq!(
        migrate(&from, &to).await,
        [
            "ALTER TABLE \"orders\" DROP CONSTRAINT \"orders_user_id_users_id_fkey\";",
            "ALTER TABLE \"users\" ALTER COLUMN \"id\" SET DATA TYPE bigint USING \"id\"::bigint;",
            "ALTER TABLE \"orders\" ADD CONSTRAINT \"orders_user_id_users_id_fkey\" FOREIGN KEY (\"user_id\") REFERENCES \"users\"(\"id\");",
        ]
    );
}

#[tokio::test]
async fn a_default_stays_when_only_the_length_of_a_text_changes() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        #[column(sql_type = "varchar(10)", default = "none")]
        name: String,
        #[column(sql_type = "char(4)", default = "none")]
        code: String,
    }
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        #[column(sql_type = "varchar(20)", default = "none")]
        name: String,
        #[column(sql_type = "char(8)", default = "none")]
        code: String,
    }

    assert_eq!(
        migrate(&Schema::new().table(before), &Schema::new().table(after)).await,
        [
            "ALTER TABLE \"users\" ALTER COLUMN \"name\" SET DATA TYPE varchar(20) USING \"name\"::varchar(20);",
            "ALTER TABLE \"users\" ALTER COLUMN \"code\" SET DATA TYPE char(8) USING \"code\"::char(8);",
        ]
    );
}

#[tokio::test]
async fn a_serial_can_have_a_quote_in_its_name() {
    #[derive(Table)]
    #[table(name = "it's", ident = before)]
    struct Before {
        id: i32,
    }
    #[derive(Table)]
    #[table(name = "it's", ident = after)]
    struct After {
        #[column(sql_type = "serial")]
        id: i32,
    }

    let (_, rows) = migrate_rows(
        &Schema::new().table(before),
        &Schema::new().table(after),
        "insert into \"it's\" values (4)",
        "insert into \"it's\" values (default) returning id",
    )
    .await;
    assert_eq!(rows, ["5"]);
}

// Postgres makes a serial `not null`, also when the field is an `Option`.
#[tokio::test]
async fn an_optional_serial_that_becomes_an_integer_can_be_null() {
    #[derive(Table)]
    #[table(name = "tickets", ident = before)]
    struct Before {
        #[column(sql_type = "serial")]
        number: Option<i32>,
    }
    #[derive(Table)]
    #[table(name = "tickets", ident = after)]
    struct After {
        number: Option<i32>,
    }

    let (_, numbers) = migrate_rows(
        &Schema::new().table(before),
        &Schema::new().table(after),
        "insert into tickets default values",
        "insert into tickets values (null) returning coalesce(number, 0)::text",
    )
    .await;

    assert_eq!(numbers, ["0"]);
}

// Postgres shortens the names of the table and the column in the name of the sequence.
#[tokio::test]
async fn a_serial_with_a_long_name_can_become_an_integer_and_back() {
    #[derive(Table)]
    #[table(name = "warehouse_inventory_adjustments", ident = with_serial)]
    struct WithSerial {
        #[column(sql_type = "serial")]
        inventory_adjustment_identifier: i32,
    }
    #[derive(Table)]
    #[table(name = "warehouse_inventory_adjustments", ident = with_integer)]
    struct WithInteger {
        inventory_adjustment_identifier: i32,
    }
    let serial = Schema::new().table(with_serial);
    let integer = Schema::new().table(with_integer);

    let statements = migrate(&serial, &integer).await;
    let sequence = "\"warehouse_inventory_adjustmen_inventory_adjustment_identifi_seq\"";
    assert_eq!(statements[1], format!("DROP SEQUENCE {sequence};"));

    let statements = migrate(&integer, &serial).await;
    assert_eq!(statements[0], format!("CREATE SEQUENCE {sequence};"));
}
