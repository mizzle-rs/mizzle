//! Enums in a snapshot and in the commands, without a case in Drizzle. The ported cases are
//! in `pg_enums.rs` and `pg_enums_of_changed_columns.rs`.

mod common;
mod git_branches;
mod migration;
mod migrations_folder;

use common::{entries, error_of, field_of_entries};
use git_branches::{MERGE, assert_refused, two_branches};
use migration::commit_each;
use migrations_folder::Folder;
use mizzle::prelude::*;
use mizzle::{Index, Schema, define};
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
    history: Vec<Status>,
}

#[derive(Table)]
#[table(name = "orders", ident = text_orders)]
struct TextOrder {
    #[column(default = "placed")]
    status: String,
    history: Vec<String>,
}

// The fields are those of drizzle-kit's
// tests/postgres/old-snapshots/format-8-linear/20260928145210_roles/snapshot.json
#[test]
fn an_enum_is_one_entry_and_its_columns_name_it() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "role")]
    enum Role {
        Admin,
        User,
    }
    #[derive(Table)]
    #[table(name = "users")]
    struct User {
        #[column(default = Some(Role::User))]
        role: Option<Role>,
        old_roles: Vec<Role>,
    }
    let schema = Schema::new().table(users).table(orders);

    assert_eq!(
        entries(&schema, "enums"),
        [
            json!({
                "values": ["admin", "user"],
                "name": "role",
                "entityType": "enums",
                "schema": "public"
            }),
            json!({
                "values": ["placed", "shipped"],
                "name": "status",
                "entityType": "enums",
                "schema": "types"
            }),
        ]
    );
    assert_eq!(field_of_entries(&schema, "schemas", "name"), ["types"]);
    let columns = entries(&schema, "columns");
    assert_eq!(
        columns[0],
        json!({
            "type": "role",
            "typeSchema": "public",
            "notNull": false,
            "dimensions": 0,
            "default": "'user'",
            "generated": null,
            "identity": null,
            "name": "role",
            "entityType": "columns",
            "schema": "public",
            "table": "users"
        })
    );
    assert_eq!(columns[1]["dimensions"], 1);
    assert_eq!(columns[2]["typeSchema"], "types");
}

#[test]
fn two_rust_enums_of_one_postgres_enum_need_the_same_labels() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "types", name = "status")]
    enum SameStatus {
        Placed,
        Shipped,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "types", name = "status")]
    enum OtherStatus {
        Shipped,
        Placed,
    }
    #[derive(Table)]
    #[table(name = "same")]
    struct Same {
        status: SameStatus,
    }
    #[derive(Table)]
    #[table(name = "others")]
    struct Other {
        status: OtherStatus,
        last_status: OtherStatus,
    }

    let schema = Schema::new().table(orders).table(same);
    assert_eq!(entries(&schema, "enums").len(), 1);
    assert_eq!(
        error_of(&schema.table(others)),
        "the schema cannot be migrated:\n\
         - two Rust enums are the Postgres enum `types.status`, with different labels: \
         `placed`, `shipped` and `shipped`, `placed`"
    );
}

// Postgres reads `"interval"` as its own type, so the column would be no enum.
#[test]
fn an_enum_in_public_cannot_have_the_name_of_a_built_in_type() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "interval")]
    enum BillingInterval {
        Month,
        Year,
    }
    #[derive(Table)]
    #[table(name = "plans")]
    struct Plan {
        interval: BillingInterval,
        old_interval: Option<BillingInterval>,
    }

    assert_eq!(
        error_of(&Schema::new().table(plans)),
        "the schema cannot be migrated:\n\
         - Postgres has a type `interval` of its own and would use it in place of the enum: \
         give the enum another name, or a schema with `#[pg_enum(schema = \"..\")]`"
    );
}

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(schema = "types", name = "status")]
enum LongerStatus {
    Lost,
    Placed,
    Shipped,
}

#[derive(Table)]
#[table(name = "orders", ident = longer_orders)]
struct LongerOrder {
    #[column(default = LongerStatus::Placed)]
    status: LongerStatus,
    history: Vec<LongerStatus>,
}

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(schema = "types", name = "status")]
enum ShorterStatus {
    Placed,
}

#[derive(Table)]
#[table(name = "orders", ident = shorter_orders)]
struct ShorterOrder {
    #[column(default = ShorterStatus::Placed)]
    status: ShorterStatus,
    history: Vec<ShorterStatus>,
}

#[test]
fn new_labels_alone_are_one_migration() {
    let folder = Folder::new("new_labels_alone_are_one_migration");
    folder.generate(&Schema::new().table(orders), "create_orders");
    let next = Schema::new().table(longer_orders);

    assert_eq!(
        folder.run(&next, &["check"]),
        Err(
            "the schema differs from the migrations, run `generate` to write the next one:\n\
             - enum `types.status` is changed"
                .to_owned()
        )
    );
    let message = folder.generate_next(&next, &[]).unwrap();
    assert!(message.starts_with("Your SQL migration: "), "{message}");
    assert_eq!(folder.migrations().len(), 2);
    assert!(folder.newest().ends_with("_next"), "{}", folder.newest());
    assert_eq!(
        folder.sql(&folder.newest()),
        "ALTER TYPE \"types\".\"status\" ADD VALUE 'lost' BEFORE 'placed';"
    );
    folder.run(&next, &["check"]).unwrap();
}

// Postgres refuses a new label in the transaction that adds it: `unsafe use of new value`.
#[tokio::test]
async fn new_labels_come_in_a_migration_before_the_one_that_uses_them() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "new_labels", name = "status")]
    enum Before {
        Placed,
        Shipped,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "new_labels_renamed", name = "status")]
    enum After {
        Draft,
        Placed,
        Shipped,
    }
    #[derive(Table)]
    #[table(schema = "new_labels", name = "orders", ident = orders_before)]
    struct OrderBefore {
        id: i32,
        status: Before,
        note: String,
    }
    #[derive(Table)]
    #[table(schema = "new_labels_renamed", name = "orders", ident = orders_after)]
    struct OrderAfter {
        id: i32,
        #[column(default = After::Draft)]
        status: After,
    }
    let folder = Folder::new("new_labels_come_in_a_migration_before");
    folder.generate(&Schema::new().table(orders_before), "create_orders");
    let next = Schema::new().table(
        define(orders_after)
            .index(Index::on(orders_after.id).where_(eq(orders_after.status, After::Draft))),
    );

    let args = [
        "--rename",
        "schema",
        "new_labels",
        "new_labels_renamed",
        "--confirm-data-loss",
        "column",
        "new_labels_renamed.orders.note",
    ];
    let message = folder.generate_next(&next, &args).unwrap();

    let migrations = folder.migrations();
    let [first, labels, rest] = migrations.as_slice() else {
        panic!("{migrations:?}");
    };
    assert!(labels.ends_with("_next_labels"), "{labels}");
    assert!(rest.ends_with("_next"), "{rest}");
    assert_eq!(
        message,
        format!(
            "Your SQL migrations, two because Postgres cannot use a new label of an enum in \
             the migration that adds it:\n  {}\n  {}",
            folder.display(&format!("{labels}/migration.sql")),
            folder.display(&format!("{rest}/migration.sql")),
        )
    );
    assert_eq!(
        folder.sql(labels),
        "ALTER TYPE \"new_labels\".\"status\" ADD VALUE 'draft' BEFORE 'placed';"
    );
    let sql = folder.sql(rest);
    assert!(
        sql.starts_with("ALTER SCHEMA \"new_labels\" RENAME TO"),
        "{sql}"
    );
    assert!(sql.contains("-- Data loss: deletes the column"), "{sql}");
    assert!(sql.contains("SET DEFAULT 'draft'"), "{sql}");
    assert!(!sql.contains("ADD VALUE"), "{sql}");
    assert_eq!(
        folder.snapshot(labels)["prevIds"],
        json!([folder.snapshot(first)["id"]])
    );
    assert_eq!(
        folder.snapshot(rest)["prevIds"],
        json!([folder.snapshot(labels)["id"]])
    );
    folder.run(&next, &["check"]).unwrap();

    let sql: Vec<String> = migrations.iter().map(|name| folder.sql(name)).collect();
    commit_each(&sql, &["new_labels", "new_labels_renamed"]).await;
}

#[test]
fn a_removed_label_needs_no_confirmation_and_no_migration_of_its_own() {
    let folder = Folder::new("a_removed_label_needs_no_confirmation");
    folder.generate(&Schema::new().table(orders), "create_orders");
    let next = Schema::new().table(shorter_orders).table(notes);

    folder.generate_next(&next, &[]).unwrap();
    assert_eq!(folder.migrations().len(), 2);
    let sql = folder.sql(&folder.newest());
    assert!(sql.contains("DROP TYPE \"types\".\"status\";"), "{sql}");
    assert!(!sql.contains("Data loss"), "{sql}");
    folder.run(&next, &["check"]).unwrap();
}

#[test]
fn a_text_that_becomes_an_enum_or_back_needs_no_confirmation() {
    let folder = Folder::new("a_text_that_becomes_an_enum_or_back");
    folder.generate(&Schema::new().table(text_orders), "create_orders");

    folder
        .generate_next(&Schema::new().table(orders), &[])
        .unwrap();
    folder
        .generate_next(&Schema::new().table(text_orders), &[])
        .unwrap();
    let sql = folder.sql(&folder.newest());
    assert!(sql.contains(r#"USING "status"::text;"#), "{sql}");
    assert!(!sql.contains("Data loss"), "{sql}");
}

#[test]
fn an_enum_that_becomes_a_short_text_needs_a_confirmation() {
    #[derive(Table)]
    #[table(name = "orders", ident = short_orders)]
    struct ShortOrder {
        #[column(sql_type = "varchar(3)", default = "placed")]
        status: String,
        history: Vec<String>,
    }
    let folder = Folder::new("an_enum_that_becomes_a_short_text");
    folder.generate(&Schema::new().table(orders), "create_orders");
    let next = Schema::new().table(short_orders);

    let error = folder.generate_next(&next, &[]).unwrap_err();
    assert!(
        error.ends_with(
            "column `public.orders.status` changes from `types.status` to `varchar(3)`, \
             which can cut or change its values:\n  \
             if intended: --confirm-data-loss column public.orders.status"
        ),
        "{error}"
    );
    let confirmation = ["--confirm-data-loss", "column", "public.orders.status"];
    folder.generate_next(&next, &confirmation).unwrap();
}

// The schema has no table, so nothing is lost and there is nothing to answer.
#[test]
fn a_schema_that_only_has_enums_is_replaced_without_a_question() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "enums", name = "status")]
    enum MovedStatus {
        Placed,
        Shipped,
    }
    #[derive(Table)]
    #[table(name = "orders", ident = moved_orders)]
    struct MovedOrder {
        #[column(default = MovedStatus::Placed)]
        status: MovedStatus,
        history: Vec<MovedStatus>,
    }
    let before = Schema::new().table(orders);
    let after = Schema::new().table(moved_orders);

    let folder = Folder::new("a_schema_that_only_has_enums");
    folder.generate(&before, "create_orders");
    folder.generate_next(&after, &[]).unwrap();
    let sql = folder.sql(&folder.newest());
    assert!(sql.ends_with("DROP SCHEMA \"types\";\n"), "{sql}");

    // A rename does it without new values in every row.
    let folder = Folder::new("a_schema_that_only_has_enums_is_renamed");
    folder.generate(&before, "create_orders");
    folder
        .generate_next(&after, &["--rename", "schema", "types", "enums"])
        .unwrap();
    assert_eq!(
        folder.sql(&folder.newest()),
        "ALTER SCHEMA \"types\" RENAME TO \"enums\";\n"
    );
}

#[derive(Table)]
#[table(schema = "types", name = "notes")]
struct Note {
    text: String,
}

#[derive(Table)]
#[table(name = "returns")]
struct Return {
    status: Status,
}

fn with_orders() -> Schema {
    Schema::new().table(orders)
}

#[test]
fn a_merge_keeps_the_enum_of_one_branch() {
    #[derive(Table)]
    #[table(name = "users")]
    struct User {
        id: i64,
    }
    let base = Schema::new().table(notes);
    let (folder, _) = two_branches(
        "a_merge_keeps_the_enum",
        &base,
        [
            &[(base.clone().table(orders), &[])],
            &[(base.clone().table(users), &[])],
        ],
    );
    let both = base.table(orders).table(users);

    folder.run(&both, &MERGE).unwrap();
    folder.run(&both, &["check"]).unwrap();
}

// Postgres refuses it: a table has a type of its name.
#[test]
fn a_merge_refuses_an_enum_and_a_table_of_one_name() {
    #[derive(Table)]
    #[table(schema = "types", name = "status")]
    struct StatusTable {
        text: String,
    }
    let base = Schema::new().table(notes);
    let (folder, _) = two_branches(
        "a_merge_refuses_an_enum_and_a_table",
        &base,
        [
            &[(base.clone().table(orders), &[])],
            &[(base.clone().table(status), &[])],
        ],
    );

    let error = folder.run(&base, &MERGE).unwrap_err();

    let line = "\n- enum `types.status` and table `types.status`, which have the same name\n";
    assert!(error.contains(line), "{error}");
}

#[test]
fn a_merge_joins_new_labels_and_a_new_column_of_the_enum() {
    #[derive(Table)]
    #[table(name = "returns", ident = longer_returns)]
    struct LongerReturn {
        status: LongerStatus,
    }
    let label = Schema::new().table(longer_orders);
    let (folder, _) = two_branches(
        "a_merge_joins_labels",
        &with_orders(),
        [&[(label, &[])], &[(with_orders().table(returns), &[])]],
    );
    let both = Schema::new().table(longer_orders).table(longer_returns);

    folder.run(&both, &MERGE).unwrap();
    folder.run(&both, &["check"]).unwrap();
}

// The migration that creates the enum again does not know the new column, so Postgres
// refuses it where the other branch ran first.
#[test]
fn a_merge_refuses_a_removed_label_and_a_new_column_of_the_enum() {
    let label = Schema::new().table(shorter_orders);
    assert_refused(
        "a_merge_refuses_a_removed_label",
        &with_orders(),
        [&[(label, &[])], &[(with_orders().table(returns), &[])]],
        &[
            "enum `types.status`, which has a removed, moved or renamed label, and column \
           `public.returns.status`",
        ],
    );
}

// The migration that creates the enum again would give the column its enum back.
#[test]
fn a_merge_refuses_a_removed_label_and_a_column_that_leaves_the_enum() {
    #[derive(Table)]
    #[table(name = "orders", ident = text_status_orders)]
    struct TextStatusOrder {
        #[column(default = "placed")]
        status: String,
        history: Vec<Status>,
    }
    let label = Schema::new().table(shorter_orders);
    let column = Schema::new().table(text_status_orders);
    assert_refused(
        "a_merge_refuses_a_column_that_leaves",
        &with_orders(),
        [&[(label, &[])], &[(column, &[])]],
        &[
            "enum `types.status`, which has a removed, moved or renamed label, and column \
           `public.orders.status`",
        ],
    );
}

#[test]
fn a_merge_joins_a_removed_label_and_a_column_of_another_type() {
    let label = Schema::new().table(shorter_orders);
    let (folder, _) = two_branches(
        "a_merge_joins_a_removed_label",
        &with_orders(),
        [&[(label, &[])], &[(with_orders().table(notes), &[])]],
    );

    let both = Schema::new().table(shorter_orders).table(notes);
    folder.run(&both, &MERGE).unwrap();
}
