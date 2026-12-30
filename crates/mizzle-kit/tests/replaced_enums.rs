//! What a migration does around an enum that lost a label or has them in another order.
//! Postgres can only create such an enum again. Every migration here runs on Postgres, and
//! Drizzle's fails, unless a comment says something else. The ported cases are in
//! `pg_enum_labels.rs`.

mod migration;

use migration::{migrate, migrate_rows, migrate_with_renames};
use mizzle::prelude::*;
use mizzle::{Index, IntoSchemaTable, Schema, define};
use mizzle_kit::Rename;

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "status")]
enum OldStatus {
    Placed,
    Lost,
    Shipped,
}

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "status")]
enum Status {
    Placed,
    Shipped,
}

#[derive(Table)]
#[table(name = "orders", ident = old_orders)]
struct OldOrder {
    id: i32,
    status: OldStatus,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i32,
    status: Status,
}

const TO_TEXT: &str = r#"ALTER TABLE "orders" ALTER COLUMN "status" SET DATA TYPE text;"#;
const DROP: &str = r#"DROP TYPE "status";"#;
const CREATE: &str = r#"CREATE TYPE "status" AS ENUM('placed', 'shipped');"#;
const TO_ENUM: &str = r#"ALTER TABLE "orders" ALTER COLUMN "status" SET DATA TYPE "status" USING "status"::"status";"#;

/// The statements between two states of one table, after Postgres ran them.
async fn change(from: impl IntoSchemaTable, to: impl IntoSchemaTable) -> Vec<String> {
    migrate(&Schema::new().table(from), &Schema::new().table(to)).await
}

// Drizzle's migration works too.
#[tokio::test]
async fn the_rows_keep_their_labels() {
    let (statements, rows) = migrate_rows(
        &Schema::new().table(old_orders),
        &Schema::new().table(orders),
        "insert into orders values (1, 'shipped'), (2, 'placed')",
        "select status from orders order by status",
    )
    .await;

    assert_eq!(statements, [TO_TEXT, DROP, CREATE, TO_ENUM]);
    assert_eq!(rows, ["placed", "shipped"]);
}

// As in Drizzle. The whole migration is rolled back, so nothing is lost.
#[tokio::test]
#[should_panic(expected = "invalid input value for enum status")]
async fn a_row_with_a_removed_label_stops_the_migration() {
    migrate_rows(
        &Schema::new().table(old_orders),
        &Schema::new().table(orders),
        "insert into orders values (1, 'lost')",
        "select status from orders",
    )
    .await;
}

// Between the two types the column is a text, and `status = 'placed'` compares it with a
// label of the old enum, which Postgres refuses.
#[tokio::test]
async fn checks_and_indexes_that_compare_the_column_are_created_again() {
    let from = define(old_orders)
        .check("known", ne(old_orders.status, OldStatus::Lost))
        .check("positive", gt(old_orders.id, 0))
        .index(
            Index::on(old_orders.id)
                .name("placed")
                .where_(eq(old_orders.status, OldStatus::Placed)),
        )
        .index(Index::on(sql!(bool, "({} = 'placed')", old_orders.status)).name("is_placed"))
        .index(Index::on(old_orders.status).name("plain"));
    let to = define(orders)
        // It changes in the same migration.
        .check("known", ne(orders.status, Status::Shipped))
        .check("positive", gt(orders.id, 0))
        .index(
            Index::on(orders.id)
                .name("placed")
                .where_(eq(orders.status, Status::Placed)),
        )
        .index(Index::on(sql!(bool, "({} = 'placed')", orders.status)).name("is_placed"))
        .index(Index::on(orders.status).name("plain"));

    assert_eq!(
        change(from, to).await,
        [
            r#"ALTER TABLE "orders" DROP CONSTRAINT "known";"#,
            r#"DROP INDEX "placed";"#,
            r#"DROP INDEX "is_placed";"#,
            TO_TEXT,
            DROP,
            CREATE,
            TO_ENUM,
            r#"CREATE INDEX "placed" ON "orders" ("id") WHERE "status" = 'placed';"#,
            r#"CREATE INDEX "is_placed" ON "orders" (("status" = 'placed'));"#,
            r#"ALTER TABLE "orders" ADD CONSTRAINT "known" CHECK ("status" <> 'shipped');"#,
        ]
    );
}

#[tokio::test]
async fn a_removed_check_and_an_index_that_loses_a_column_are_dropped_once() {
    #[derive(Table)]
    #[table(name = "orders", ident = orders_with_only_a_status)]
    struct OrderWithOnlyAStatus {
        status: Status,
    }
    let from = define(old_orders)
        .check("known", ne(old_orders.status, OldStatus::Lost))
        .index(
            Index::on(old_orders.id)
                .name("placed")
                .where_(eq(old_orders.status, OldStatus::Placed)),
        );
    let to = define(orders_with_only_a_status).index(
        Index::on(orders_with_only_a_status.status)
            .name("placed")
            .where_(eq(orders_with_only_a_status.status, Status::Placed)),
    );

    assert_eq!(
        change(from, to).await,
        [
            r#"ALTER TABLE "orders" DROP CONSTRAINT "known";"#,
            r#"DROP INDEX "placed";"#,
            TO_TEXT,
            DROP,
            CREATE,
            TO_ENUM,
            r#"ALTER TABLE "orders" DROP COLUMN "id";"#,
            r#"CREATE INDEX "placed" ON "orders" ("status") WHERE "status" = 'placed';"#,
        ]
    );
}

#[tokio::test]
async fn a_foreign_key_of_the_column_is_added_again() {
    macro_rules! statuses {
        ($($ident:ident, $struct:ident, $type:ty;)*) => {
            $(
                #[derive(Table)]
                #[table(name = "statuses", ident = $ident)]
                struct $struct {
                    #[column(primary_key)]
                    status: $type,
                }
            )*
        };
    }
    statuses! {
        old_statuses, OldStatusRow, OldStatus;
        statuses, StatusRow, Status;
    }
    let from = Schema::new()
        .table(old_statuses)
        .table(define(old_orders).foreign_key(old_orders.status, old_statuses.status));
    let to = Schema::new()
        .table(statuses)
        .table(define(orders).foreign_key(orders.status, statuses.status));

    let statements = migrate(&from, &to).await;
    assert_eq!(
        statements.first().unwrap(),
        r#"ALTER TABLE "orders" DROP CONSTRAINT "orders_status_statuses_status_fkey";"#
    );
    assert_eq!(
        statements.last().unwrap(),
        r#"ALTER TABLE "orders" ADD CONSTRAINT "orders_status_statuses_status_fkey" FOREIGN KEY ("status") REFERENCES "statuses"("status");"#
    );
    assert_eq!(statements.len(), 8);
}

// Postgres drops no type that a column still has.
#[tokio::test]
async fn columns_and_tables_of_the_enum_come_and_go_around_it() {
    #[derive(Table)]
    #[table(name = "orders", ident = orders_before)]
    struct OrderBefore {
        status: OldStatus,
        removed: OldStatus,
        number: i32,
    }
    #[derive(Table)]
    #[table(name = "orders", ident = orders_after)]
    struct OrderAfter {
        status: Status,
        #[column(primary_key)]
        added: Status,
    }
    #[derive(Table)]
    #[table(name = "returns")]
    struct Return {
        #[column(default = Status::Shipped)]
        status: Status,
    }
    #[derive(Table)]
    #[table(name = "notes")]
    struct Note {
        text: String,
    }
    let from = Schema::new().table(orders_before);
    let to = Schema::new()
        .table(orders_after)
        .table(returns)
        .table(notes);

    assert_eq!(
        migrate(&from, &to).await,
        [
            "CREATE TABLE \"notes\" (\n\t\"text\" text NOT NULL\n);\n",
            r#"ALTER TABLE "orders" DROP COLUMN "removed";"#,
            TO_TEXT,
            DROP,
            CREATE,
            TO_ENUM,
            "CREATE TABLE \"returns\" (\n\t\"status\" \"status\" DEFAULT 'shipped'::\"status\" NOT NULL\n);\n",
            r#"ALTER TABLE "orders" ADD COLUMN "added" "status";"#,
            r#"ALTER TABLE "orders" ADD PRIMARY KEY ("added");"#,
            r#"ALTER TABLE "orders" DROP COLUMN "number";"#,
        ]
    );
}

// Drizzle's migration changes the column back to the enum first, which a row with a removed
// label does not survive.
#[tokio::test]
async fn a_column_that_leaves_the_enum_can_have_a_removed_label() {
    #[derive(Table)]
    #[table(name = "orders", ident = orders_before)]
    struct OrderBefore {
        #[column(default = OldStatus::Lost)]
        status: OldStatus,
        other: OldStatus,
    }
    #[derive(Table)]
    #[table(name = "orders", ident = orders_after)]
    struct OrderAfter {
        #[column(default = "lost")]
        status: String,
        other: Status,
    }

    let (statements, rows) = migrate_rows(
        &Schema::new().table(orders_before),
        &Schema::new().table(orders_after),
        "insert into orders values (default, 'placed')",
        "select status from orders",
    )
    .await;
    assert_eq!(rows, ["lost"]);
    assert_eq!(
        statements,
        [
            TO_TEXT,
            r#"ALTER TABLE "orders" ALTER COLUMN "status" DROP DEFAULT;"#,
            r#"ALTER TABLE "orders" ALTER COLUMN "other" SET DATA TYPE text;"#,
            DROP,
            CREATE,
            r#"ALTER TABLE "orders" ALTER COLUMN "other" SET DATA TYPE "status" USING "other"::"status";"#,
            r#"ALTER TABLE "orders" ALTER COLUMN "status" SET DATA TYPE text USING "status"::text;"#,
            r#"ALTER TABLE "orders" ALTER COLUMN "status" SET DEFAULT 'lost';"#,
        ]
    );
}

// Drizzle's migration works too.
#[tokio::test]
async fn other_enums_and_other_tables_stay_as_they_are() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "crm", name = "status")]
    enum CrmStatus {
        Placed,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "size")]
    enum Size {
        Small,
    }
    #[derive(Table)]
    #[table(name = "leads")]
    struct Lead {
        status: CrmStatus,
        size: Size,
    }
    let leads_with_check = || define(leads).check("placed", eq(leads.status, CrmStatus::Placed));

    assert_eq!(
        migrate(
            &Schema::new().table(old_orders).table(leads_with_check()),
            &Schema::new().table(orders).table(leads_with_check())
        )
        .await,
        [TO_TEXT, DROP, CREATE, TO_ENUM]
    );
}

#[tokio::test]
async fn columns_can_swap_two_enums_that_both_are_replaced() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "state")]
    enum OldState {
        Placed,
        Shipped,
        Unknown,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "state")]
    enum State {
        Shipped,
        Placed,
    }
    #[derive(Table)]
    #[table(name = "orders", ident = orders_before)]
    struct OrderBefore {
        a: OldStatus,
        b: OldState,
    }
    #[derive(Table)]
    #[table(name = "orders", ident = orders_after)]
    struct OrderAfter {
        a: State,
        b: Status,
    }

    let (_, rows) = migrate_rows(
        &Schema::new().table(orders_before),
        &Schema::new().table(orders_after),
        "insert into orders values ('shipped', 'placed')",
        "select a || ' ' || b || ' ' || pg_typeof(a) from orders",
    )
    .await;
    assert_eq!(rows, ["shipped placed state"]);
}

// Drizzle's migration works too.
#[tokio::test]
async fn not_null_changes_after_the_enum() {
    #[derive(Table)]
    #[table(name = "orders", ident = nullable_orders)]
    struct NullableOrder {
        id: i32,
        #[column(default = Some(Status::Placed))]
        status: Option<Status>,
    }

    assert_eq!(
        change(old_orders, nullable_orders).await,
        [
            TO_TEXT,
            DROP,
            CREATE,
            TO_ENUM,
            r#"ALTER TABLE "orders" ALTER COLUMN "status" SET DEFAULT 'placed'::"status";"#,
            r#"ALTER TABLE "orders" ALTER COLUMN "status" DROP NOT NULL;"#,
        ]
    );
}

// Drizzle's migration works too.
#[tokio::test]
async fn the_enum_of_a_renamed_table_is_replaced_under_the_new_name() {
    #[derive(Table)]
    #[table(name = "sales")]
    struct Sale {
        id: i32,
        state: Status,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(old_orders),
            &Schema::new().table(sales),
            &[
                Rename::table("public.orders", "sales"),
                Rename::column("public.sales.status", "state"),
            ]
        )
        .await,
        [
            r#"ALTER TABLE "orders" RENAME TO "sales";"#,
            r#"ALTER TABLE "sales" RENAME COLUMN "status" TO "state";"#,
            r#"ALTER TABLE "sales" ALTER COLUMN "state" SET DATA TYPE text;"#,
            DROP,
            CREATE,
            r#"ALTER TABLE "sales" ALTER COLUMN "state" SET DATA TYPE "status" USING "state"::"status";"#,
        ]
    );
}

// Drizzle does not double the quote.
#[tokio::test]
async fn new_labels_go_before_the_next_old_one_and_their_quotes_are_doubled() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "status")]
    enum LongerStatus {
        #[mizzle(label = "won't ship")]
        WontShip,
        Draft,
        Placed,
        #[mizzle(label = "at the customer's")]
        AtTheCustomer,
        Shipped,
    }
    #[derive(Table)]
    #[table(name = "orders", ident = longer_orders)]
    struct LongerOrder {
        id: i32,
        status: LongerStatus,
    }

    let (statements, rows) = migrate_rows(
        &Schema::new().table(orders),
        &Schema::new().table(longer_orders),
        "insert into orders values (1, 'placed')",
        "select enumlabel from pg_enum where enumtypid = 'pg_temp.status'::regtype \
         order by enumsortorder",
    )
    .await;
    assert_eq!(
        statements,
        [
            r#"ALTER TYPE "status" ADD VALUE 'won''t ship' BEFORE 'placed';"#,
            r#"ALTER TYPE "status" ADD VALUE 'draft' BEFORE 'placed';"#,
            r#"ALTER TYPE "status" ADD VALUE 'at the customer''s' BEFORE 'shipped';"#,
        ]
    );
    let labels = LongerStatus::LABELS;
    assert_eq!(rows, labels);
}
