//! `generate --rename label`, where Drizzle has one case, which it skips. It is in
//! `pg_enum_labels.rs`. Every migration here that changes something runs on Postgres.

mod git_branches;
mod migration;
mod migrations_folder;

use git_branches::assert_refused;
use migration::{commit_each, migrate_rows_with_renames, migrate_with_renames};
use migrations_folder::Folder;
use mizzle::prelude::*;
use mizzle::{Index, Schema, define};
use mizzle_kit::Rename;
use serde_json::json;

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "status")]
enum Status {
    Placed,
    Shipped,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    #[column(default = 1)]
    id: i32,
    #[column(default = Status::Placed)]
    status: Status,
}

/// `Placed` has the new name `Ordered`.
#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "status")]
enum NewStatus {
    Ordered,
    Shipped,
}

#[derive(Table)]
#[table(name = "orders", ident = new_orders)]
struct NewOrder {
    #[column(default = 1)]
    id: i32,
    #[column(default = NewStatus::Ordered)]
    status: NewStatus,
}

const RENAME: &str = r#"ALTER TYPE "status" RENAME VALUE 'placed' TO 'ordered';"#;

fn placed_to_ordered() -> [Rename; 1] {
    [Rename::label("public.status.placed", "ordered")]
}

#[test]
fn a_renamed_label_is_written_to_the_migration_and_the_snapshot() {
    let folder = Folder::new("a_renamed_label_is_written");
    folder.generate(&Schema::new().table(orders), "create_orders");
    let next = Schema::new().table(new_orders);

    let rename = ["--rename", "label", "public.status.placed", "ordered"];
    folder.generate_next(&next, &rename).unwrap();

    let newest = folder.newest();
    assert_eq!(folder.sql(&newest), RENAME);
    assert_eq!(
        folder.snapshot(&newest)["renames"],
        json!(["public.status.placed->public.status.ordered"])
    );
    folder.run(&next, &["check"]).unwrap();
    assert!(
        folder
            .generate_next(&next, &[])
            .unwrap()
            .starts_with("No schema changes")
    );
}

// Postgres renames the label in the default of an array too. The kit does not read the text
// of an array, so it sets the same default again, which changes no row.
#[tokio::test]
async fn the_default_of_an_array_is_set_again() {
    #[derive(Table)]
    #[table(name = "orders", ident = array_orders)]
    struct ArrayOrder {
        #[column(default = vec![Status::Placed, Status::Shipped])]
        history: Vec<Status>,
    }
    #[derive(Table)]
    #[table(name = "orders", ident = new_array_orders)]
    struct NewArrayOrder {
        #[column(default = vec![NewStatus::Ordered, NewStatus::Shipped])]
        history: Vec<NewStatus>,
    }

    let (statements, rows) = migrate_rows_with_renames(
        &Schema::new().table(array_orders),
        &Schema::new().table(new_array_orders),
        &placed_to_ordered(),
        "insert into orders values ('{placed}'), (default)",
        "select history from orders order by history",
    )
    .await;

    assert_eq!(
        statements,
        [
            RENAME,
            r#"ALTER TABLE "orders" ALTER COLUMN "history" SET DEFAULT '{ordered,shipped}'::"status"[];"#,
        ]
    );
    assert_eq!(rows, ["{ordered}", "{ordered,shipped}"]);
}

// The text of an expression names the label, so the check and the partial index are created
// again, as after `--rename column`.
#[tokio::test]
async fn only_what_compares_the_column_with_the_label_is_created_again() {
    #[derive(Table)]
    #[table(name = "statuses")]
    struct StatusRow {
        #[column(primary_key)]
        status: Status,
    }
    #[derive(Table)]
    #[table(name = "statuses", ident = new_statuses)]
    struct NewStatusRow {
        #[column(primary_key)]
        status: NewStatus,
    }
    let from = Schema::new().table(statuses).table(
        define(orders)
            .check("not_placed", ne(orders.status, Status::Placed))
            .check("not_shipped", ne(orders.status, Status::Shipped))
            .index(Index::on(orders.status))
            .index(
                Index::on(orders.id)
                    .name("placed")
                    .where_(eq(orders.status, Status::Placed)),
            )
            .foreign_key(orders.status, statuses.status),
    );
    let to = Schema::new().table(new_statuses).table(
        define(new_orders)
            .check("not_placed", ne(new_orders.status, NewStatus::Ordered))
            .check("not_shipped", ne(new_orders.status, NewStatus::Shipped))
            .index(Index::on(new_orders.status))
            .index(
                Index::on(new_orders.id)
                    .name("placed")
                    .where_(eq(new_orders.status, NewStatus::Ordered)),
            )
            .foreign_key(new_orders.status, new_statuses.status),
    );

    assert_eq!(
        migrate_with_renames(&from, &to, &placed_to_ordered()).await,
        [
            RENAME,
            r#"DROP INDEX "placed";"#,
            r#"CREATE INDEX "placed" ON "orders" ("id") WHERE "status" = 'ordered';"#,
            r#"ALTER TABLE "orders" DROP CONSTRAINT "not_placed", ADD CONSTRAINT "not_placed" CHECK ("status" <> 'ordered');"#,
        ]
    );
}

// Postgres refuses to use a new label in the transaction that adds it, but not a renamed one.
#[tokio::test]
async fn the_same_migration_can_use_the_new_label() {
    #[derive(Table)]
    #[table(name = "returns")]
    struct Return {
        #[column(default = "placed")]
        state: String,
    }
    #[derive(Table)]
    #[table(name = "returns", ident = new_returns)]
    struct NewReturn {
        #[column(default = NewStatus::Ordered)]
        state: NewStatus,
        #[column(default = NewStatus::Ordered)]
        before: NewStatus,
    }
    #[derive(Table)]
    #[table(name = "refunds")]
    struct Refund {
        #[column(default = NewStatus::Ordered)]
        status: NewStatus,
    }

    let (statements, rows) = migrate_rows_with_renames(
        &Schema::new().table(orders).table(returns),
        &Schema::new()
            .table(new_orders)
            .table(new_returns)
            .table(refunds),
        &placed_to_ordered(),
        // The text is what the enum has after the rename.
        "insert into returns values ('ordered')",
        "select state from returns",
    )
    .await;

    assert_eq!(
        statements,
        [
            RENAME,
            "CREATE TABLE \"refunds\" (\n\t\"status\" \"status\" DEFAULT 'ordered'::\"status\" NOT NULL\n);\n",
            r#"ALTER TABLE "returns" ADD COLUMN "before" "status" DEFAULT 'ordered'::"status" NOT NULL;"#,
            r#"ALTER TABLE "returns" ALTER COLUMN "state" DROP DEFAULT;"#,
            r#"ALTER TABLE "returns" ALTER COLUMN "state" SET DATA TYPE "status" USING "state"::"status";"#,
            r#"ALTER TABLE "returns" ALTER COLUMN "state" SET DEFAULT 'ordered'::"status";"#,
        ]
    );
    assert_eq!(rows, ["ordered"]);
}

#[tokio::test]
async fn the_same_label_of_another_enum_and_the_same_text_stay() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "return_status")]
    enum ReturnStatus {
        Placed,
    }
    #[derive(Table)]
    #[table(name = "returns")]
    struct Return {
        #[column(default = ReturnStatus::Placed)]
        status: ReturnStatus,
        #[column(default = "placed")]
        note: String,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "crm", name = "status")]
    enum LeadStatus {
        Placed,
    }
    #[derive(Table)]
    #[table(name = "leads")]
    struct Lead {
        #[column(default = LeadStatus::Placed)]
        status: LeadStatus,
    }
    let others = || Schema::new().table(leads).table(returns);

    assert_eq!(
        migrate_with_renames(
            &others().table(orders),
            &others().table(new_orders),
            &placed_to_ordered(),
        )
        .await,
        [RENAME]
    );
}

// The old name of a label has the new names of its schema and its enum, in any order of the
// renames.
#[tokio::test]
async fn everything_around_a_label_can_be_renamed_too() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "types", name = "status")]
    enum Before {
        Placed,
        Shipped,
    }
    #[derive(Table)]
    #[table(name = "orders", ident = orders_before)]
    struct OrderBefore {
        #[column(default = Before::Placed)]
        status: Before,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "enums", name = "order_status")]
    enum After {
        Ordered,
        Shipped,
    }
    #[derive(Table)]
    #[table(name = "purchases")]
    struct Purchase {
        #[column(default = After::Ordered)]
        state: After,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(orders_before),
            &Schema::new().table(purchases),
            &[
                Rename::column("public.purchases.status", "state"),
                Rename::table("public.orders", "purchases"),
                Rename::label("enums.order_status.placed", "ordered"),
                Rename::enum_("enums.status", "order_status"),
                Rename::schema("types", "enums"),
            ],
        )
        .await,
        [
            "ALTER SCHEMA \"types\" RENAME TO \"enums\";\n",
            r#"ALTER TYPE "enums"."status" RENAME TO "order_status";"#,
            r#"ALTER TYPE "enums"."order_status" RENAME VALUE 'placed' TO 'ordered';"#,
            r#"ALTER TABLE "orders" RENAME TO "purchases";"#,
            r#"ALTER TABLE "purchases" RENAME COLUMN "status" TO "state";"#,
        ]
    );
}

// The enum is created again because of the other label. Without the rename, the row with
// `placed` would stop the migration.
#[tokio::test]
async fn a_label_can_be_renamed_and_moved_while_another_one_is_removed() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "status")]
    enum Before {
        Placed,
        Lost,
        Shipped,
    }
    #[derive(Table)]
    #[table(name = "orders", ident = orders_before)]
    struct OrderBefore {
        #[column(default = Before::Placed)]
        status: Before,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "status")]
    enum After {
        Shipped,
        Ordered,
    }
    #[derive(Table)]
    #[table(name = "orders", ident = orders_after)]
    struct OrderAfter {
        #[column(default = After::Ordered)]
        status: After,
    }

    let (statements, rows) = migrate_rows_with_renames(
        &Schema::new().table(orders_before),
        &Schema::new().table(orders_after),
        &placed_to_ordered(),
        "insert into orders values ('placed'), ('shipped')",
        "select status from orders order by status",
    )
    .await;

    assert_eq!(
        statements,
        [
            RENAME,
            r#"ALTER TABLE "orders" ALTER COLUMN "status" SET DATA TYPE text;"#,
            r#"ALTER TABLE "orders" ALTER COLUMN "status" DROP DEFAULT;"#,
            r#"DROP TYPE "status";"#,
            r#"CREATE TYPE "status" AS ENUM('shipped', 'ordered');"#,
            r#"ALTER TABLE "orders" ALTER COLUMN "status" SET DATA TYPE "status" USING "status"::"status";"#,
            r#"ALTER TABLE "orders" ALTER COLUMN "status" SET DEFAULT 'ordered'::"status";"#,
        ]
    );
    assert_eq!(rows, ["shipped", "ordered"]);
}

// The new labels come first, so their place is given by the old name.
#[tokio::test]
async fn new_labels_come_in_a_migration_before_the_rename() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "renamed_labels", name = "status")]
    enum Before {
        Placed,
        Shipped,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "renamed_labels", name = "status")]
    enum After {
        Draft,
        Ordered,
        Shipped,
        Returned,
    }
    #[derive(Table)]
    #[table(schema = "renamed_labels", name = "orders", ident = orders_before)]
    struct OrderBefore {
        #[column(default = Before::Placed)]
        status: Before,
    }
    #[derive(Table)]
    #[table(schema = "renamed_labels", name = "orders", ident = orders_after)]
    struct OrderAfter {
        #[column(default = After::Ordered)]
        status: After,
    }
    let folder = Folder::new("new_labels_come_before_the_rename");
    folder.generate(&Schema::new().table(orders_before), "create_orders");
    let next = Schema::new().table(orders_after);

    let rename = [
        "--rename",
        "label",
        "renamed_labels.status.placed",
        "ordered",
    ];
    folder.generate_next(&next, &rename).unwrap();

    let migrations = folder.migrations();
    let [_, labels, rest] = migrations.as_slice() else {
        panic!("{migrations:?}");
    };
    assert_eq!(
        folder.sql(labels),
        "ALTER TYPE \"renamed_labels\".\"status\" ADD VALUE 'draft' BEFORE 'placed';\
         --> statement-breakpoint\n\
         ALTER TYPE \"renamed_labels\".\"status\" ADD VALUE 'returned';"
    );
    assert_eq!(folder.snapshot(labels)["renames"], json!([]));
    assert_eq!(
        folder.sql(rest),
        "ALTER TYPE \"renamed_labels\".\"status\" RENAME VALUE 'placed' TO 'ordered';"
    );
    folder.run(&next, &["check"]).unwrap();

    let sql: Vec<String> = migrations.iter().map(|name| folder.sql(name)).collect();
    commit_each(&sql, &["renamed_labels"]).await;
}

// `Snapshot::statements_since` has both in one list, where the old name is gone already.
#[tokio::test]
async fn a_new_label_is_added_beside_the_new_name_in_one_list_of_statements() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "status")]
    enum DraftStatus {
        Draft,
        Ordered,
        Shipped,
    }
    #[derive(Table)]
    #[table(name = "orders", ident = draft_orders)]
    struct DraftOrder {
        #[column(default = 1)]
        id: i32,
        #[column(default = DraftStatus::Ordered)]
        status: DraftStatus,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(orders),
            &Schema::new().table(draft_orders),
            &placed_to_ordered(),
        )
        .await,
        [
            RENAME,
            r#"ALTER TYPE "status" ADD VALUE 'draft' BEFORE 'ordered';"#,
        ]
    );
}

// The snapshot has a dot between the names and `->` between the old and the new one.
#[tokio::test]
async fn a_label_can_hold_every_character() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "step")]
    enum Before {
        #[mizzle(label = "a->b.c")]
        First,
        #[mizzle(label = "it's")]
        Second,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "step")]
    enum After {
        #[mizzle(label = "a -> b")]
        First,
        #[mizzle(label = "that's ->")]
        Second,
    }
    #[derive(Table)]
    #[table(name = "steps", ident = steps_before)]
    struct StepBefore {
        #[column(default = Before::Second)]
        step: Before,
    }
    #[derive(Table)]
    #[table(name = "steps", ident = steps_after)]
    struct StepAfter {
        #[column(default = After::Second)]
        step: After,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(steps_before),
            &Schema::new().table(steps_after),
            &[
                Rename::label("public.step.a->b.c", "a -> b"),
                Rename::label("public.step.it's", "that's ->"),
            ],
        )
        .await,
        [
            "ALTER TYPE \"step\" RENAME VALUE 'a->b.c' TO 'a -> b';",
            "ALTER TYPE \"step\" RENAME VALUE 'it''s' TO 'that''s ->';",
        ]
    );
}

#[test]
fn a_rename_of_a_label_that_does_not_fit_is_an_error() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "status")]
    enum LongerStatus {
        Placed,
        Ordered,
        Shipped,
    }
    #[derive(Table)]
    #[table(name = "orders", ident = longer_orders)]
    struct LongerOrder {
        status: LongerStatus,
    }
    let folder = Folder::new("a_rename_of_a_label_that_does_not_fit");
    folder.generate(&Schema::new().table(orders), "create_orders");
    let how_to_write =
        "Write `schema.enum.label`, with the new names of a renamed schema and a renamed enum";

    let cases = [
        (
            Schema::new().table(new_orders),
            ["status.placed", "ordered"],
            format!(
                "cannot rename label `status.placed`: the last migration has no such label. \
                 {how_to_write}"
            ),
        ),
        // It is a column.
        (
            Schema::new().table(new_orders),
            ["public.orders.status", "ordered"],
            format!(
                "cannot rename label `public.orders.status`: the last migration has no such \
                 label. {how_to_write}"
            ),
        ),
        (
            Schema::new().table(longer_orders),
            ["public.status.placed", "ordered"],
            "cannot rename label `public.status.placed`: the schema in the code still has it"
                .to_owned(),
        ),
        (
            Schema::new().table(new_orders),
            ["public.status.placed", "new"],
            "cannot rename label `public.status.placed` to `new`: the schema in the code has no \
             new label of this name"
                .to_owned(),
        ),
        // Both have it, so it is not new.
        (
            Schema::new().table(new_orders),
            ["public.status.placed", "shipped"],
            "cannot rename label `public.status.placed` to `shipped`: the schema in the code has \
             no new label of this name"
                .to_owned(),
        ),
        // The enum is gone too.
        (
            Schema::new(),
            ["public.status.placed", "ordered"],
            "cannot rename label `public.status.placed` to `ordered`: the schema in the code has \
             no new label of this name"
                .to_owned(),
        ),
    ];
    for (schema, [from, to], message) in cases {
        assert_eq!(
            folder.generate_next(&schema, &["--rename", "label", from, to]),
            Err(message),
        );
    }
    assert_eq!(folder.migrations().len(), 1);
}

// Where the rename ran first, the other migration does not find the old label.
#[test]
fn a_merge_refuses_a_renamed_label_and_a_new_column_of_the_enum() {
    #[derive(Table)]
    #[table(name = "returns")]
    struct Return {
        #[column(default = Status::Placed)]
        status: Status,
    }
    let base = || Schema::new().table(orders);
    let renamed = Schema::new().table(new_orders);
    let rename: &[&str] = &["--rename", "label", "public.status.placed", "ordered"];
    assert_refused(
        "a_merge_refuses_a_renamed_label",
        &base(),
        [&[(renamed, rename)], &[(base().table(returns), &[])]],
        &[
            "enum `public.status`, which has a removed, moved or renamed label, and column `public.returns.status`",
        ],
    );
}
