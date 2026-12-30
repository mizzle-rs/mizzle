//! Identity columns where Drizzle has no test, or where its migration fails or gives a new
//! row the number of an old one.

mod common;
mod migration;

use common::{error_of, field_of_entries};
use migration::{History, create, migrate, migrate_rows, migrate_with_renames, snapshot};
use mizzle::prelude::*;
use mizzle::{Schema, define};
use mizzle_kit::{Rename, Snapshot};
use serde_json::json;

#[derive(Table)]
#[table(name = "orders", ident = plain_orders)]
struct PlainOrder {
    number: i32,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    #[column(generated_always_as_identity)]
    number: i32,
}

#[test]
fn the_snapshot_has_drizzles_fields() {
    #[derive(Table)]
    #[table(name = "users")]
    struct User {
        #[column(generated_always_as_identity)]
        id: i64,
        #[column(generated_by_default_as_identity(
            name = "steps",
            increment = -2,
            start_with = -10,
            cache = 5,
            cycle
        ))]
        step: i16,
        age: i32,
    }

    assert_eq!(
        field_of_entries(&Schema::new().table(users), "columns", "identity"),
        [
            json!({
                "name": "users_id_seq",
                "type": "always",
                "increment": "1",
                "minValue": "1",
                "maxValue": "9223372036854775807",
                "startWith": "1",
                "cache": 1,
                "cycle": false,
            }),
            json!({
                "name": "steps",
                "type": "byDefault",
                "increment": "-2",
                "minValue": "-32768",
                "maxValue": "-1",
                "startWith": "-10",
                "cache": 5,
                "cycle": true,
            }),
            json!(null),
        ]
    );
}

#[test]
fn a_snapshot_file_gives_the_identity_back() {
    let snapshot = snapshot(&Schema::new().table(orders));
    let file = snapshot.to_json().unwrap();
    assert_eq!(Snapshot::from_json(&file).unwrap(), snapshot);
}

// Drizzle has these methods only on its three integer columns.
#[test]
fn an_identity_column_that_is_not_an_integer_is_refused() {
    #[derive(Table)]
    #[table(name = "users")]
    struct User {
        #[column(generated_always_as_identity)]
        id: String,
        #[column(generated_by_default_as_identity)]
        numbers: Vec<i32>,
        #[column(generated_always_as_identity, sql_type = "bigserial")]
        serial: i64,
    }

    assert_eq!(
        error_of(&Schema::new().table(users)),
        "the schema cannot be migrated:\n\
         - column `public.users.id` is an identity column of the type `text`: \
         Postgres needs `smallint`, `integer` or `bigint`\n\
         - column `public.users.numbers` is an identity column of the type `integer[]`: \
         Postgres needs `smallint`, `integer` or `bigint`\n\
         - column `public.users.serial` is an identity column of the type `bigserial`: \
         Postgres needs `smallint`, `integer` or `bigint`"
    );
}

// Postgres makes every identity column `not null`, as Drizzle's types do.
#[tokio::test]
async fn an_optional_identity_column_is_not_null() {
    #[derive(Table)]
    #[table(name = "orders")]
    struct Order {
        #[column(generated_by_default_as_identity)]
        number: Option<i32>,
    }

    let schema = Schema::new().table(orders);
    assert_eq!(field_of_entries(&schema, "columns", "notNull"), [true]);
    create(&schema).await;
}

// Drizzle gives the smallest `smallint` as the minimum of every type.
#[tokio::test]
async fn a_descending_identity_starts_at_minus_one() {
    #[derive(Table)]
    #[table(name = "orders")]
    struct Order {
        #[column(generated_always_as_identity(increment = -1))]
        number: i32,
    }

    assert_eq!(
        create(&Schema::new().table(orders)).await,
        [
            "CREATE TABLE \"orders\" (\n\t\"number\" integer GENERATED ALWAYS AS IDENTITY (sequence name \"orders_number_seq\" INCREMENT BY -1 MINVALUE -2147483648 MAXVALUE -1 START WITH -1 CACHE 1)\n);\n"
        ]
    );
}

#[tokio::test]
async fn a_column_that_becomes_an_identity_continues_after_its_highest_number() {
    let (_, rows) = migrate_rows(
        &Schema::new().table(plain_orders),
        &Schema::new().table(orders),
        "insert into orders values (7), (3)",
        "insert into orders values (default), (default) returning number",
    )
    .await;
    assert_eq!(rows, ["8", "9"]);
}

#[tokio::test]
async fn an_empty_column_that_becomes_an_identity_starts_at_its_first_number() {
    #[derive(Table)]
    #[table(name = "orders", ident = orders_from_1000)]
    struct OrderFrom1000 {
        #[column(generated_always_as_identity(start_with = 1000))]
        number: i32,
    }

    let (_, rows) = migrate_rows(
        &Schema::new().table(plain_orders),
        &Schema::new().table(orders_from_1000),
        "delete from orders",
        "insert into orders values (default) returning number",
    )
    .await;
    assert_eq!(rows, ["1000"]);
}

#[tokio::test]
async fn a_column_that_becomes_a_descending_identity_continues_below_its_lowest_number() {
    #[derive(Table)]
    #[table(name = "orders", ident = descending_orders)]
    struct DescendingOrder {
        #[column(generated_always_as_identity(increment = -1))]
        number: i32,
    }

    let (statements, rows) = migrate_rows(
        &Schema::new().table(plain_orders),
        &Schema::new().table(descending_orders),
        "insert into orders values (7), (-3)",
        "insert into orders values (default) returning number",
    )
    .await;
    assert_eq!(
        statements[1],
        "SELECT setval('\"orders_number_seq\"', (SELECT LEAST(MIN(\"number\") - 1, -1) FROM \"orders\"), false);"
    );
    assert_eq!(rows, ["-4"]);
}

// Drizzle leaves out `SET NOT NULL`, and Postgres then refuses the identity.
#[tokio::test]
async fn a_nullable_column_with_a_default_can_become_an_identity() {
    #[derive(Table)]
    #[table(schema = "shop", name = "it's", ident = before)]
    struct Before {
        #[column(default = Some(1))]
        number: Option<i32>,
    }
    #[derive(Table)]
    #[table(schema = "shop", name = "it's", ident = after)]
    struct After {
        #[column(generated_always_as_identity)]
        number: i64,
    }

    let (statements, rows) = migrate_rows(
        &Schema::new().table(before),
        &Schema::new().table(after),
        "insert into shop.\"it's\" values (4)",
        "insert into shop.\"it's\" values (default) returning number",
    )
    .await;
    assert_eq!(
        statements,
        [
            "ALTER TABLE \"shop\".\"it's\" ALTER COLUMN \"number\" DROP DEFAULT;",
            "ALTER TABLE \"shop\".\"it's\" ALTER COLUMN \"number\" SET DATA TYPE bigint USING \"number\"::bigint;",
            "ALTER TABLE \"shop\".\"it's\" ALTER COLUMN \"number\" SET NOT NULL;",
            "ALTER TABLE \"shop\".\"it's\" ALTER COLUMN \"number\" ADD GENERATED ALWAYS AS IDENTITY (sequence name \"shop\".\"it's_number_seq\" INCREMENT BY 1 MINVALUE 1 MAXVALUE 9223372036854775807 START WITH 1 CACHE 1);",
            "SELECT setval('\"shop\".\"it''s_number_seq\"', (SELECT GREATEST(MAX(\"number\") + 1, 1) FROM \"shop\".\"it's\"), false);",
        ]
    );
    assert_eq!(rows, ["5"]);
}

/// Two serial columns, which one migration turns into identities.
#[derive(Table)]
#[table(schema = "shop", name = "events", ident = serial_events)]
struct SerialEvent {
    #[column(sql_type = "bigserial")]
    first: i64,
    #[column(sql_type = "bigserial")]
    second: i64,
}

/// The numbers of the next event after both serial columns became identities. `insert`
/// fills the table before that.
async fn numbers_after_serials(insert: &str) -> String {
    #[derive(Table)]
    #[table(schema = "shop", name = "events")]
    struct Event {
        #[column(generated_always_as_identity)]
        first: i64,
        #[column(generated_always_as_identity(start_with = 10))]
        second: i64,
    }

    let (_, rows) = migrate_rows(
        &Schema::new().table(serial_events),
        &Schema::new().table(events),
        insert,
        "insert into shop.events values (default, default) returning first || ' ' || second",
    )
    .await;
    rows.concat()
}

// Drizzle starts at 1 again, also when somebody outside the database knows the old numbers.
#[tokio::test]
async fn a_serial_that_becomes_an_identity_does_not_repeat_the_numbers_of_deleted_rows() {
    let insert = "insert into shop.events select from generate_series(1, 20); \
                  delete from shop.events";
    assert_eq!(numbers_after_serials(insert).await, "21 21");
}

#[tokio::test]
async fn a_serial_that_becomes_an_identity_continues_after_rows_that_chose_their_number() {
    let insert = "insert into shop.events values (30, 40)";
    assert_eq!(numbers_after_serials(insert).await, "31 41");
}

#[tokio::test]
async fn an_unused_serial_that_becomes_an_identity_starts_at_its_first_number() {
    assert_eq!(
        numbers_after_serials("delete from shop.events").await,
        "1 10"
    );
}

#[tokio::test]
async fn a_serial_without_numbers_left_can_become_a_larger_identity() {
    #[derive(Table)]
    #[table(name = "orders", ident = serial_orders)]
    struct SerialOrder {
        #[column(sql_type = "serial")]
        number: i32,
    }
    #[derive(Table)]
    #[table(name = "orders", ident = big_orders)]
    struct BigOrder {
        #[column(generated_always_as_identity)]
        number: i64,
    }

    let (_, rows) = migrate_rows(
        &Schema::new().table(serial_orders),
        &Schema::new().table(big_orders),
        "select setval('orders_number_seq', 2147483647)",
        "insert into orders values (default) returning number",
    )
    .await;
    assert_eq!(rows, ["2147483648"]);
}

#[tokio::test]
async fn a_serial_that_becomes_a_descending_identity_ignores_the_old_sequence() {
    #[derive(Table)]
    #[table(schema = "shop", name = "events")]
    struct Event {
        #[column(generated_always_as_identity(increment = -1))]
        first: i64,
        #[column(sql_type = "bigserial")]
        second: i64,
    }

    let (statements, rows) = migrate_rows(
        &Schema::new().table(serial_events),
        &Schema::new().table(events),
        "insert into shop.events values (default, default)",
        "insert into shop.events values (default, default) returning first",
    )
    .await;
    assert_eq!(rows, ["-1"]);
    assert_eq!(
        statements.last().unwrap(),
        "DROP SEQUENCE \"shop\".\"mizzle_replaced_serial\";"
    );
}

#[tokio::test]
async fn an_identity_that_becomes_a_serial_continues_after_its_highest_number() {
    #[derive(Table)]
    #[table(name = "orders", ident = serial_orders)]
    struct SerialOrder {
        #[column(sql_type = "serial")]
        number: i32,
    }

    let (statements, rows) = migrate_rows(
        &Schema::new().table(orders),
        &Schema::new().table(serial_orders),
        "insert into orders values (default), (default)",
        "insert into orders values (default) returning number",
    )
    .await;
    assert_eq!(
        statements[..2],
        [
            "ALTER TABLE \"orders\" ALTER COLUMN \"number\" DROP IDENTITY;",
            "CREATE SEQUENCE \"orders_number_seq\";",
        ]
    );
    assert_eq!(rows, ["3"]);
}

#[tokio::test]
async fn an_identity_that_gets_a_default_loses_its_sequence_first() {
    #[derive(Table)]
    #[table(name = "orders", ident = orders_with_default)]
    struct OrderWithDefault {
        #[column(default = 7)]
        number: i32,
    }

    assert_eq!(
        migrate(
            &Schema::new().table(orders),
            &Schema::new().table(orders_with_default)
        )
        .await,
        [
            "ALTER TABLE \"orders\" ALTER COLUMN \"number\" DROP IDENTITY;",
            "ALTER TABLE \"orders\" ALTER COLUMN \"number\" SET DEFAULT 7;",
        ]
    );
}

#[tokio::test]
async fn an_identity_with_a_larger_type_gets_the_larger_maximum() {
    #[derive(Table)]
    #[table(name = "orders", ident = big_orders)]
    struct BigOrder {
        #[column(generated_always_as_identity)]
        number: i64,
    }

    let (statements, rows) = migrate_rows(
        &Schema::new().table(orders),
        &Schema::new().table(big_orders),
        "insert into orders values (default)",
        "insert into orders values (default) returning number",
    )
    .await;
    assert_eq!(
        statements,
        [
            "ALTER TABLE \"orders\" ALTER COLUMN \"number\" SET DATA TYPE bigint USING \"number\"::bigint;",
            "ALTER TABLE \"orders\" ALTER COLUMN \"number\" SET MAXVALUE 9223372036854775807;",
        ]
    );
    assert_eq!(rows, ["2"]);

    migrate(
        &Schema::new().table(big_orders),
        &Schema::new().table(orders),
    )
    .await;
}

#[tokio::test]
async fn an_identity_can_start_and_stop_to_cycle_and_get_another_minimum() {
    #[derive(Table)]
    #[table(name = "orders", ident = cycling_orders)]
    struct CyclingOrder {
        #[column(generated_always_as_identity(min_value = -5, start_with = 1, cycle))]
        number: i32,
    }

    let one_way = Schema::new().table(orders);
    let cycling = Schema::new().table(cycling_orders);
    assert_eq!(
        migrate(&one_way, &cycling).await,
        ["ALTER TABLE \"orders\" ALTER COLUMN \"number\" SET MINVALUE -5 SET CYCLE;",]
    );
    assert_eq!(
        migrate(&cycling, &one_way).await,
        ["ALTER TABLE \"orders\" ALTER COLUMN \"number\" SET MINVALUE 1 SET NO CYCLE;",]
    );
}

#[derive(Table)]
#[table(schema = "shop", name = "orders", ident = shop_orders)]
struct ShopOrder {
    #[column(generated_always_as_identity(name = "order_numbers"))]
    number: i32,
}

// Drizzle writes nothing for another name.
#[tokio::test]
async fn a_sequence_with_another_name_is_renamed() {
    #[derive(Table)]
    #[table(schema = "shop", name = "orders", ident = unnamed_orders)]
    struct UnnamedOrder {
        #[column(generated_always_as_identity)]
        number: i32,
    }

    let mut history = History::start(&Schema::new().table(unnamed_orders));
    assert_eq!(
        history.next(&Schema::new().table(shop_orders), &[]),
        ["ALTER SEQUENCE \"shop\".\"orders_number_seq\" RENAME TO \"order_numbers\";"]
    );
    // Without a name of its own the sequence keeps the one that it has.
    assert_eq!(
        history.next(&Schema::new().table(unnamed_orders), &[]),
        Vec::<String>::new()
    );
    assert_eq!(
        history.next(&Schema::new().table(shop_orders), &[]),
        Vec::<String>::new()
    );
    history.run().await;
}

#[derive(Table)]
#[table(schema = "crm", name = "purchases")]
struct Purchase {
    #[column(generated_always_as_identity)]
    id: i32,
}

// Postgres moves the sequence with its table, but does not rename it.
#[tokio::test]
async fn a_renamed_and_moved_identity_column_keeps_its_sequence() {
    #[derive(Table)]
    #[table(schema = "crm", name = "purchases", ident = purchases_from_9)]
    struct PurchaseFrom9 {
        #[column(generated_always_as_identity(name = "purchase_ids", start_with = 9))]
        id: i32,
    }
    #[derive(Table)]
    #[table(schema = "shop", name = "orders", ident = unnamed_orders)]
    struct UnnamedOrder {
        #[column(generated_always_as_identity)]
        number: i32,
    }

    let renames = [
        Rename::table("shop.orders", "crm.purchases"),
        Rename::column("crm.purchases.number", "id"),
    ];
    let mut history = History::start(&Schema::new().table(unnamed_orders));
    assert_eq!(
        history.next(&Schema::new().table(purchases), &renames),
        [
            "CREATE SCHEMA \"crm\";\n",
            "ALTER TABLE \"shop\".\"orders\" RENAME TO \"purchases\";",
            "ALTER TABLE \"shop\".\"purchases\" SET SCHEMA \"crm\";\n",
            "ALTER TABLE \"crm\".\"purchases\" RENAME COLUMN \"number\" TO \"id\";",
            "DROP SCHEMA \"shop\";\n",
        ]
    );
    assert_eq!(
        history.next(&Schema::new().table(purchases_from_9), &[]),
        [
            "ALTER SEQUENCE \"crm\".\"orders_number_seq\" RENAME TO \"purchase_ids\";",
            "ALTER TABLE \"crm\".\"purchases\" ALTER COLUMN \"id\" SET START WITH 9;",
        ]
    );
    history.run().await;
}

#[tokio::test]
async fn a_column_can_get_a_new_name_and_an_identity_in_one_migration() {
    let renames = [
        Rename::table("public.orders", "crm.purchases"),
        Rename::column("crm.purchases.number", "id"),
    ];
    let statements = migrate_with_renames(
        &Schema::new().table(plain_orders),
        &Schema::new().table(define(purchases)),
        &renames,
    )
    .await;
    assert_eq!(
        statements.last().map(String::as_str),
        Some(
            "SELECT setval('\"crm\".\"purchases_id_seq\"', (SELECT GREATEST(MAX(\"id\") + 1, 1) FROM \"crm\".\"purchases\"), false);"
        )
    );
}

#[tokio::test]
async fn an_identity_column_can_have_a_unique_constraint() {
    #[derive(Table)]
    #[table(name = "orders")]
    struct Order {
        #[column(generated_always_as_identity)]
        number: i32,
    }

    assert_eq!(
        create(&Schema::new().table(define(orders).unique(orders.number))).await,
        [
            "CREATE TABLE \"orders\" (\n\t\"number\" integer UNIQUE GENERATED ALWAYS AS IDENTITY (sequence name \"orders_number_seq\" INCREMENT BY 1 MINVALUE 1 MAXVALUE 2147483647 START WITH 1 CACHE 1)\n);\n"
        ]
    );
}

// Postgres checks the start against the minimum after each statement.
#[tokio::test]
async fn the_minimum_and_the_start_can_rise_together() {
    #[derive(Table)]
    #[table(name = "orders", ident = from_one)]
    struct FromOne {
        #[column(generated_always_as_identity)]
        number: i64,
    }
    #[derive(Table)]
    #[table(name = "orders", ident = from_forty)]
    struct FromForty {
        #[column(generated_always_as_identity(min_value = 40))]
        number: i64,
    }

    let (statements, _) = migrate_rows(
        &Schema::new().table(from_one),
        &Schema::new().table(from_forty),
        "insert into orders select from generate_series(1, 50)",
        "select 1",
    )
    .await;

    assert_eq!(
        statements,
        ["ALTER TABLE \"orders\" ALTER COLUMN \"number\" SET MINVALUE 40 SET START WITH 40;"]
    );
}
