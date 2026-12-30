//! Checks and indexes with an expression, around a column that gets another type. Drizzle
//! leaves them in place and has no test for it. Postgres then compares the new type with the
//! old constant, which fails for most types. Every migration here runs on Postgres.

mod migration;

use migration::{migrate, migrate_rows, migrate_with_renames};
use mizzle::prelude::*;
use mizzle::{Index, IntoSchemaTable, Schema, define};
use mizzle_kit::Rename;

#[derive(Table)]
#[table(name = "users", ident = old_users)]
struct OldUser {
    id: i32,
    level: String,
}

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    level: i32,
}

const TO_INTEGER: &str =
    r#"ALTER TABLE "users" ALTER COLUMN "level" SET DATA TYPE integer USING "level"::integer;"#;

/// The statements between two states of one table, after Postgres ran them.
async fn change(from: impl IntoSchemaTable, to: impl IntoSchemaTable) -> Vec<String> {
    migrate(&Schema::new().table(from), &Schema::new().table(to)).await
}

#[tokio::test]
async fn only_the_checks_and_indexes_that_name_the_column_are_created_again() {
    let from = define(old_users)
        .check("known", sql!("{} is not null", old_users.level))
        .check("positive", gt(old_users.id, 0))
        .index(
            Index::on(old_users.id)
                .name("leveled")
                .where_(sql!("{} is not null", old_users.level)),
        )
        .index(Index::on(sql!(bool, "({} is null)", old_users.level)).name("is_new"))
        .index(Index::on(old_users.level).name("plain"));
    let to = define(users)
        .check("known", sql!("{} is not null", users.level))
        .check("positive", gt(users.id, 0))
        .index(
            Index::on(users.id)
                .name("leveled")
                .where_(sql!("{} is not null", users.level)),
        )
        .index(Index::on(sql!(bool, "({} is null)", users.level)).name("is_new"))
        .index(Index::on(users.level).name("plain"));

    assert_eq!(
        change(from, to).await,
        [
            r#"ALTER TABLE "users" DROP CONSTRAINT "known";"#,
            r#"DROP INDEX "leveled";"#,
            r#"DROP INDEX "is_new";"#,
            TO_INTEGER,
            r#"CREATE INDEX "leveled" ON "users" ("id") WHERE "level" is not null;"#,
            r#"CREATE INDEX "is_new" ON "users" (("level" is null));"#,
            r#"ALTER TABLE "users" ADD CONSTRAINT "known" CHECK ("level" is not null);"#,
        ]
    );
}

#[tokio::test]
async fn a_check_and_an_index_can_change_together_with_the_type() {
    let from = define(old_users)
        .check("known", ne(old_users.level, ""))
        .check("short", sql!("length({}) < 5", old_users.level))
        .index(
            Index::on(old_users.id)
                .name("leveled")
                .where_(ne(old_users.level, "0")),
        );
    let to = define(users).check("known", gt(users.level, 0)).index(
        Index::on(users.id)
            .name("leveled")
            .where_(ne(users.level, 0)),
    );

    assert_eq!(
        change(from, to).await,
        [
            r#"ALTER TABLE "users" DROP CONSTRAINT "short";"#,
            r#"ALTER TABLE "users" DROP CONSTRAINT "known";"#,
            r#"DROP INDEX "leveled";"#,
            TO_INTEGER,
            r#"CREATE INDEX "leveled" ON "users" ("id") WHERE "level" <> 0;"#,
            r#"ALTER TABLE "users" ADD CONSTRAINT "known" CHECK ("level" > 0);"#,
        ]
    );
}

// The text of the check and of the index is the same before and after. Postgres refuses
// `types.order_status <> types.status`.
#[tokio::test]
async fn an_enum_can_get_a_new_name_without_a_rename() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "status")]
    enum Status {
        Placed,
        Lost,
    }
    #[derive(Table)]
    #[table(name = "orders", ident = old_orders)]
    struct OldOrder {
        status: Status,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "order_status")]
    enum OrderStatus {
        Placed,
        Lost,
    }
    #[derive(Table)]
    #[table(name = "orders")]
    struct Order {
        status: OrderStatus,
    }
    let from = define(old_orders)
        .check("known", ne(old_orders.status, Status::Lost))
        .index(
            Index::on(old_orders.status)
                .name("placed")
                .where_(eq(old_orders.status, Status::Placed)),
        );
    let to = define(orders)
        .check("known", ne(orders.status, OrderStatus::Lost))
        .index(
            Index::on(orders.status)
                .name("placed")
                .where_(eq(orders.status, OrderStatus::Placed)),
        );

    assert_eq!(
        change(from, to).await,
        [
            r#"CREATE TYPE "order_status" AS ENUM('placed', 'lost');"#,
            r#"ALTER TABLE "orders" DROP CONSTRAINT "known";"#,
            r#"DROP INDEX "placed";"#,
            r#"ALTER TABLE "orders" ALTER COLUMN "status" SET DATA TYPE "order_status" USING "status"::text::"order_status";"#,
            r#"CREATE INDEX "placed" ON "orders" ("status") WHERE "status" = 'placed';"#,
            r#"ALTER TABLE "orders" ADD CONSTRAINT "known" CHECK ("status" <> 'lost');"#,
            r#"DROP TYPE "status";"#,
        ]
    );
}

// Postgres can convert this check itself, but it keeps the constant of the old type, which
// then depends on the time zone of the session.
#[tokio::test]
async fn the_constant_of_a_check_gets_the_new_type_too() {
    #[derive(Table)]
    #[table(name = "events", ident = old_events)]
    struct OldEvent {
        #[column(sql_type = "timestamp")]
        at: String,
    }
    #[derive(Table)]
    #[table(name = "events")]
    struct Event {
        #[column(sql_type = "timestamp with time zone")]
        at: String,
    }
    let from = define(old_events).check("recent", sql!("{} > '2020-01-01Z'", old_events.at));
    let to = define(events).check("recent", sql!("{} > '2020-01-01Z'", events.at));

    let (_, rows) = migrate_rows(
        &Schema::new().table(from),
        &Schema::new().table(to),
        "insert into events values ('2026-12-25')",
        "select pg_get_constraintdef(oid) like '%::timestamp with time zone%' \
         from pg_constraint where conrelid = 'events'::regclass and conname = 'recent'",
    )
    .await;
    assert_eq!(rows, ["t"]);
}

// `text_pattern_ops` takes only a text.
#[tokio::test]
async fn an_index_with_an_operator_class_is_created_again() {
    let from = define(old_users)
        .index(Index::on(sql!(String, "{} text_pattern_ops", old_users.level)).name("by_level"));
    let to = define(users).index(Index::on(sql!(i32, "{} int4_ops", users.level)).name("by_level"));

    assert_eq!(
        change(from, to).await,
        [
            r#"DROP INDEX "by_level";"#,
            TO_INTEGER,
            r#"CREATE INDEX "by_level" ON "users" ("level" int4_ops);"#,
        ]
    );
}

#[tokio::test]
async fn an_index_that_also_loses_a_column_is_dropped_once() {
    #[derive(Table)]
    #[table(name = "users", ident = users_without_id)]
    struct UserWithoutId {
        level: i32,
    }
    let from = define(old_users).index(
        Index::on(old_users.id)
            .name("leveled")
            .where_(ne(old_users.level, "")),
    );
    let to = define(users_without_id).index(
        Index::on(users_without_id.level)
            .name("leveled")
            .where_(ne(users_without_id.level, 0)),
    );

    assert_eq!(
        change(from, to).await,
        [
            r#"DROP INDEX "leveled";"#,
            r#"ALTER TABLE "users" DROP COLUMN "id";"#,
            TO_INTEGER,
            r#"CREATE INDEX "leveled" ON "users" ("level") WHERE "level" <> 0;"#,
        ]
    );
}

#[tokio::test]
async fn a_column_of_the_same_name_in_another_table_does_not_count() {
    #[derive(Table)]
    #[table(name = "games")]
    struct Game {
        level: String,
    }
    let games_with_check = || define(games).check("known", ne(games.level, ""));

    assert_eq!(
        migrate(
            &Schema::new().table(old_users).table(games_with_check()),
            &Schema::new().table(users).table(games_with_check()),
        )
        .await,
        [TO_INTEGER]
    );
}

// The check of the last migration has the old name of the column.
#[tokio::test]
async fn a_renamed_column_can_get_another_type() {
    #[derive(Table)]
    #[table(name = "players")]
    struct Player {
        id: i32,
        rank: i32,
    }
    let from = define(old_users)
        .check("known", ne(old_users.level, ""))
        // It does not name the column any more.
        .check("identified", ne(old_users.level, "none"));
    let to = define(players)
        .check("known", ne(players.rank, 0))
        .check("identified", gt(players.id, 0));

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(from),
            &Schema::new().table(to),
            &[
                Rename::table("public.users", "players"),
                Rename::column("public.players.level", "rank"),
            ]
        )
        .await,
        [
            r#"ALTER TABLE "users" RENAME TO "players";"#,
            r#"ALTER TABLE "players" RENAME COLUMN "level" TO "rank";"#,
            r#"ALTER TABLE "players" DROP CONSTRAINT "known";"#,
            r#"ALTER TABLE "players" DROP CONSTRAINT "identified";"#,
            r#"ALTER TABLE "players" ALTER COLUMN "rank" SET DATA TYPE integer USING "rank"::integer;"#,
            r#"ALTER TABLE "players" ADD CONSTRAINT "known" CHECK ("rank" <> 0);"#,
            r#"ALTER TABLE "players" ADD CONSTRAINT "identified" CHECK ("id" > 0);"#,
        ]
    );
}

#[tokio::test]
async fn a_renamed_column_can_have_an_enum_that_loses_a_label() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "status")]
    enum OldStatus {
        Placed,
        Lost,
    }
    #[derive(Table)]
    #[table(name = "orders", ident = old_orders)]
    struct OldOrder {
        status: OldStatus,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "status")]
    enum Status {
        Placed,
    }
    #[derive(Table)]
    #[table(name = "orders")]
    struct Order {
        state: Status,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new()
                .table(define(old_orders).check("known", ne(old_orders.status, OldStatus::Lost))),
            &Schema::new().table(define(orders).check("known", eq(orders.state, Status::Placed))),
            &[Rename::column("public.orders.status", "state")]
        )
        .await,
        [
            r#"ALTER TABLE "orders" RENAME COLUMN "status" TO "state";"#,
            r#"ALTER TABLE "orders" DROP CONSTRAINT "known";"#,
            r#"ALTER TABLE "orders" ALTER COLUMN "state" SET DATA TYPE text;"#,
            r#"DROP TYPE "status";"#,
            r#"CREATE TYPE "status" AS ENUM('placed');"#,
            r#"ALTER TABLE "orders" ALTER COLUMN "state" SET DATA TYPE "status" USING "state"::"status";"#,
            r#"ALTER TABLE "orders" ADD CONSTRAINT "known" CHECK ("state" = 'placed');"#,
        ]
    );
}

// The renamed columns have the same new name as the converted one. Their checks are
// replaced in one statement, as in Drizzle.
#[tokio::test]
async fn a_renamed_column_of_another_table_does_not_count() {
    #[derive(Table)]
    #[table(name = "games", ident = old_games)]
    struct OldGame {
        rank: i32,
    }
    #[derive(Table)]
    #[table(name = "games")]
    struct Game {
        level: i32,
    }
    #[derive(Table)]
    #[table(schema = "crm", name = "users", ident = old_leads)]
    struct OldLead {
        rank: i32,
    }
    #[derive(Table)]
    #[table(schema = "crm", name = "users", ident = leads)]
    struct Lead {
        level: i32,
    }
    let from = Schema::new()
        .table(old_users)
        .table(define(old_games).check("known", gt(old_games.rank, 0)))
        .table(define(old_leads).check("known", gt(old_leads.rank, 0)));
    let to = Schema::new()
        .table(users)
        .table(define(games).check("known", gt(games.level, 0)))
        .table(define(leads).check("known", gt(leads.level, 0)));

    assert_eq!(
        migrate_with_renames(
            &from,
            &to,
            &[
                Rename::column("public.games.rank", "level"),
                Rename::column("crm.users.rank", "level"),
            ]
        )
        .await,
        [
            r#"ALTER TABLE "games" RENAME COLUMN "rank" TO "level";"#,
            r#"ALTER TABLE "crm"."users" RENAME COLUMN "rank" TO "level";"#,
            TO_INTEGER,
            r#"ALTER TABLE "games" DROP CONSTRAINT "known", ADD CONSTRAINT "known" CHECK ("level" > 0);"#,
            r#"ALTER TABLE "crm"."users" DROP CONSTRAINT "known", ADD CONSTRAINT "known" CHECK ("level" > 0);"#,
        ]
    );
}
