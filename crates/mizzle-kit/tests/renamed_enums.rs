//! `generate --rename enum`, without a case in Drizzle. The ported cases are in
//! `pg_enums_renamed.rs`.

mod git_branches;
mod migration;
mod migrations_folder;

use git_branches::assert_refused;
use migration::{commit_each, migrate_with_renames};
use migrations_folder::Folder;
use mizzle::prelude::*;
use mizzle::{Index, Schema, define};
use mizzle_kit::Rename;
use serde_json::json;

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(schema = "types", name = "status")]
enum Status {
    Placed,
    Shipped,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    #[column(default = Status::Placed)]
    status: Status,
    #[column(default = vec![Status::Placed])]
    history: Vec<Status>,
}

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(schema = "types", name = "order_status")]
enum OrderStatus {
    Placed,
    Shipped,
}

#[derive(Table)]
#[table(name = "orders", ident = renamed_orders)]
struct RenamedOrder {
    #[column(default = OrderStatus::Placed)]
    status: OrderStatus,
    #[column(default = vec![OrderStatus::Placed])]
    history: Vec<OrderStatus>,
}

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "order_status")]
enum PublicStatus {
    Placed,
    Shipped,
}

#[derive(Table)]
#[table(name = "orders", ident = public_orders)]
struct PublicOrder {
    #[column(default = PublicStatus::Placed)]
    status: PublicStatus,
    #[column(default = vec![PublicStatus::Placed])]
    history: Vec<PublicStatus>,
}

#[test]
fn a_renamed_enum_is_written_to_the_migration_and_the_snapshot() {
    let folder = Folder::new("a_renamed_enum_is_written");
    folder.generate(&Schema::new().table(orders), "create_orders");
    let next = Schema::new().table(renamed_orders);

    let rename = ["--rename", "enum", "types.status", "order_status"];
    folder.generate_next(&next, &rename).unwrap();

    let newest = folder.newest();
    assert_eq!(
        folder.sql(&newest),
        "ALTER TYPE \"types\".\"status\" RENAME TO \"order_status\";"
    );
    assert_eq!(
        folder.snapshot(&newest)["renames"],
        json!(["types.status->types.order_status"])
    );
    folder.run(&next, &["check"]).unwrap();
    assert!(
        folder
            .generate_next(&next, &[])
            .unwrap()
            .starts_with("No schema changes")
    );
}

// Postgres keeps them, because the type of the column is still the same one.
#[tokio::test]
async fn checks_indexes_and_foreign_keys_of_the_column_stay() {
    #[derive(Table)]
    #[table(name = "statuses")]
    struct StatusRow {
        #[column(primary_key)]
        status: Status,
    }
    #[derive(Table)]
    #[table(name = "statuses", ident = renamed_statuses)]
    struct RenamedStatusRow {
        #[column(primary_key)]
        status: OrderStatus,
    }
    let from = Schema::new().table(statuses).table(
        define(orders)
            .check("open", ne(orders.status, Status::Shipped))
            .index(Index::on(orders.status).where_(eq(orders.status, Status::Placed)))
            .foreign_key(orders.status, statuses.status),
    );
    let to = Schema::new().table(renamed_statuses).table(
        define(renamed_orders)
            .check("open", ne(renamed_orders.status, OrderStatus::Shipped))
            .index(
                Index::on(renamed_orders.status)
                    .where_(eq(renamed_orders.status, OrderStatus::Placed)),
            )
            .foreign_key(renamed_orders.status, renamed_statuses.status),
    );

    assert_eq!(
        migrate_with_renames(&from, &to, &[Rename::enum_("types.status", "order_status")]).await,
        ["ALTER TYPE \"types\".\"status\" RENAME TO \"order_status\";"]
    );
}

// The Postgres schema `types` has nothing else, so it goes with its enum.
#[tokio::test]
async fn an_enum_can_move_out_of_a_schema_that_is_dropped() {
    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(orders),
            &Schema::new().table(public_orders),
            &[Rename::enum_("types.status", "public.order_status")],
        )
        .await,
        [
            "ALTER TYPE \"types\".\"status\" SET SCHEMA \"public\";",
            "ALTER TYPE \"status\" RENAME TO \"order_status\";",
            "DROP SCHEMA \"types\";\n",
        ]
    );
}

#[tokio::test]
async fn an_enum_can_move_to_a_new_schema_where_a_new_table_uses_it() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "sales", name = "order_status")]
    enum SalesStatus {
        Placed,
        Shipped,
    }
    #[derive(Table)]
    #[table(name = "orders")]
    struct SalesOrder {
        #[column(default = SalesStatus::Placed)]
        status: SalesStatus,
        #[column(default = vec![SalesStatus::Placed])]
        history: Vec<SalesStatus>,
    }
    #[derive(Table)]
    #[table(name = "returns")]
    struct Return {
        status: SalesStatus,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(self::orders),
            &Schema::new().table(orders).table(returns),
            &[Rename::enum_("types.status", "sales.order_status")],
        )
        .await,
        [
            "CREATE SCHEMA \"sales\";\n",
            "ALTER TYPE \"types\".\"status\" SET SCHEMA \"sales\";",
            "ALTER TYPE \"sales\".\"status\" RENAME TO \"order_status\";",
            "CREATE TABLE \"returns\" (\n\t\"status\" \"sales\".\"order_status\" NOT NULL\n);\n",
            "DROP SCHEMA \"types\";\n",
        ]
    );
}

#[tokio::test]
async fn an_enum_with_the_same_name_or_in_the_same_schema_stays() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "crm", name = "status")]
    enum SameName {
        Lead,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "types", name = "priority")]
    enum SameSchema {
        High,
    }
    #[derive(Table)]
    #[table(name = "leads")]
    struct Lead {
        status: SameName,
        priority: SameSchema,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(orders).table(leads),
            &Schema::new().table(renamed_orders).table(leads),
            &[Rename::enum_("types.status", "order_status")],
        )
        .await,
        ["ALTER TYPE \"types\".\"status\" RENAME TO \"order_status\";"]
    );
}

// The old name of an enum has the new name of its schema, in any order of the renames.
#[tokio::test]
async fn everything_around_an_enum_can_be_renamed_too() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "enums", name = "order_status")]
    enum AfterStatus {
        Placed,
        Shipped,
    }
    #[derive(Table)]
    #[table(name = "purchases")]
    struct Purchase {
        #[column(default = AfterStatus::Placed)]
        state: AfterStatus,
        #[column(default = vec![AfterStatus::Placed])]
        history: Vec<AfterStatus>,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(orders),
            &Schema::new().table(purchases),
            &[
                Rename::column("public.purchases.status", "state"),
                Rename::table("public.orders", "purchases"),
                Rename::enum_("enums.status", "order_status"),
                Rename::schema("types", "enums"),
            ],
        )
        .await,
        [
            "ALTER SCHEMA \"types\" RENAME TO \"enums\";\n",
            "ALTER TYPE \"enums\".\"status\" RENAME TO \"order_status\";",
            "ALTER TABLE \"orders\" RENAME TO \"purchases\";",
            "ALTER TABLE \"purchases\" RENAME COLUMN \"status\" TO \"state\";",
        ]
    );
}

#[tokio::test]
async fn a_renamed_enum_that_loses_a_label_is_created_again_under_its_new_name() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "types", name = "order_status")]
    enum ShorterStatus {
        Placed,
    }
    #[derive(Table)]
    #[table(name = "orders")]
    struct ShorterOrder {
        #[column(default = ShorterStatus::Placed)]
        status: ShorterStatus,
        #[column(default = vec![ShorterStatus::Placed])]
        history: Vec<ShorterStatus>,
    }

    let statements = migrate_with_renames(
        &Schema::new().table(self::orders),
        &Schema::new().table(orders),
        &[Rename::enum_("types.status", "order_status")],
    )
    .await;
    assert_eq!(
        statements[0],
        "ALTER TYPE \"types\".\"status\" RENAME TO \"order_status\";"
    );
    assert!(statements.contains(&"DROP TYPE \"types\".\"order_status\";".to_owned()));
}

// A column that takes another enum is a change of its own, also when its old enum is renamed.
#[tokio::test]
async fn a_column_can_leave_an_enum_that_is_renamed() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "types", name = "past_status")]
    enum PastStatus {
        Placed,
        Shipped,
    }
    #[derive(Table)]
    #[table(name = "orders")]
    struct SplitOrder {
        #[column(default = OrderStatus::Placed)]
        status: OrderStatus,
        #[column(default = vec![PastStatus::Placed])]
        history: Vec<PastStatus>,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(self::orders),
            &Schema::new().table(orders),
            &[Rename::enum_("types.status", "order_status")],
        )
        .await,
        [
            "CREATE TYPE \"types\".\"past_status\" AS ENUM('placed', 'shipped');",
            "ALTER TYPE \"types\".\"status\" RENAME TO \"order_status\";",
            "ALTER TABLE \"orders\" ALTER COLUMN \"history\" DROP DEFAULT;",
            "ALTER TABLE \"orders\" ALTER COLUMN \"history\" SET DATA TYPE \
             \"types\".\"past_status\"[] USING \"history\"::text::\"types\".\"past_status\"[];",
            "ALTER TABLE \"orders\" ALTER COLUMN \"history\" SET DEFAULT \
             '{placed}'::\"types\".\"past_status\"[];",
        ]
    );
}

// The labels come first, so they are added to the old name.
#[tokio::test]
async fn new_labels_of_a_renamed_enum_come_in_a_migration_before_the_rename() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "renamed_enums", name = "status")]
    enum Before {
        Placed,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "renamed_enums", name = "order_status")]
    enum After {
        Draft,
        Placed,
    }
    #[derive(Table)]
    #[table(schema = "renamed_enums", name = "orders", ident = orders_before)]
    struct OrderBefore {
        id: i32,
        status: Before,
    }
    #[derive(Table)]
    #[table(schema = "renamed_enums", name = "orders", ident = orders_after)]
    struct OrderAfter {
        id: i32,
        #[column(default = After::Draft)]
        status: After,
    }
    let folder = Folder::new("new_labels_of_a_renamed_enum");
    folder.generate(&Schema::new().table(orders_before), "create_orders");
    let next = Schema::new().table(
        define(orders_after)
            .index(Index::on(orders_after.id).where_(eq(orders_after.status, After::Draft))),
    );

    let rename = ["--rename", "enum", "renamed_enums.status", "order_status"];
    folder.generate_next(&next, &rename).unwrap();

    let migrations = folder.migrations();
    let [_, labels, rest] = migrations.as_slice() else {
        panic!("{migrations:?}");
    };
    assert_eq!(
        folder.sql(labels),
        "ALTER TYPE \"renamed_enums\".\"status\" ADD VALUE 'draft' BEFORE 'placed';"
    );
    assert_eq!(folder.snapshot(labels)["renames"], json!([]));
    let sql = folder.sql(rest);
    assert!(
        sql.starts_with("ALTER TYPE \"renamed_enums\".\"status\" RENAME TO \"order_status\";"),
        "{sql}"
    );
    folder.run(&next, &["check"]).unwrap();

    let sql: Vec<String> = migrations.iter().map(|name| folder.sql(name)).collect();
    commit_each(&sql, &["renamed_enums"]).await;
}

#[test]
fn a_rename_of_an_enum_that_does_not_fit_is_an_error() {
    #[derive(Table)]
    #[table(name = "returns")]
    struct Return {
        status: Status,
    }
    let folder = Folder::new("a_rename_of_an_enum_that_does_not_fit");
    folder.generate(&Schema::new().table(orders), "create_orders");
    let renamed = || Schema::new().table(renamed_orders);

    let cases = [
        (
            renamed(),
            ["status", "order_status"],
            "cannot rename enum `status`: the last migration has no such enum. Write \
             `schema.enum`, with the new name of a renamed schema",
        ),
        (
            renamed().table(returns),
            ["types.status", "order_status"],
            "cannot rename enum `types.status`: the schema in the code still has it",
        ),
        (
            renamed(),
            ["types.status", "state"],
            "cannot rename enum `types.status` to `state`: the schema in the code has no new \
             enum of this name",
        ),
        // It is in another schema, which the new name has to say.
        (
            Schema::new().table(public_orders),
            ["types.status", "order_status"],
            "cannot rename enum `types.status` to `order_status`: the schema in the code has \
             no new enum of this name",
        ),
        // Every table has a type, but it is no enum.
        (
            renamed(),
            ["public.orders", "order_status"],
            "cannot rename enum `public.orders`: the last migration has no such enum. Write \
             `schema.enum`, with the new name of a renamed schema",
        ),
    ];
    for (schema, [from, to], message) in cases {
        assert_eq!(
            folder.generate_next(&schema, &["--rename", "enum", from, to]),
            Err(message.to_owned()),
        );
    }
    assert_eq!(folder.migrations().len(), 1);
}

// Where the rename ran first, the other migration does not find the old name.
#[test]
fn a_merge_refuses_a_renamed_enum_and_a_new_column_of_it() {
    #[derive(Table)]
    #[table(name = "returns")]
    struct Return {
        status: Status,
    }
    let base = || Schema::new().table(orders);
    let renamed = Schema::new().table(renamed_orders);
    let rename: &[&str] = &["--rename", "enum", "types.status", "order_status"];
    assert_refused(
        "a_merge_refuses_a_renamed_enum",
        &base(),
        [&[(renamed, rename)], &[(base().table(returns), &[])]],
        &["enum `types.status`, which is removed or renamed, and column `public.returns.status`"],
    );
}
