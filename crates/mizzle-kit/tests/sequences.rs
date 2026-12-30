//! Sequences where Drizzle has no test or does something else: their place in the snapshot
//! and among the statements, the questions of `generate`, and names that are taken.

mod common;
mod git_branches;
mod migration;
mod migrations_folder;

use common::{entries, error_of, field_of_entries};
use git_branches::{MERGE, assert_refused, two_branches};
use migration::{History, create, migrate, migrate_rows, migrate_rows_with_renames};
use migrations_folder::Folder;
use mizzle::prelude::*;
use mizzle::{Schema, Sequence};
use mizzle_kit::Rename;
use serde_json::json;

#[derive(Table)]
#[table(name = "invoices")]
struct Invoice {
    #[column(default = sql!("nextval('invoice_numbers')"))]
    number: i64,
}

#[derive(Table)]
#[table(name = "invoices", ident = invoices_without_default)]
struct InvoiceWithoutDefault {
    number: i64,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    #[column(generated_always_as_identity)]
    id: i64,
}

#[derive(Table)]
#[table(name = "purchases")]
struct Purchase {
    #[column(generated_always_as_identity)]
    id: i64,
}

#[derive(Table)]
#[table(schema = "billing", name = "keep")]
struct Keep {
    id: i32,
}

fn invoice_numbers() -> Sequence {
    Sequence::new("invoice_numbers")
}

#[expect(clippy::unwrap_used, reason = "test helpers fail the test loudly")]
fn refused(folder: &Folder, schema: &Schema, args: &[&str]) -> String {
    let migrations = folder.migrations();
    let error = folder.generate_next(schema, args).unwrap_err();
    assert_eq!(folder.migrations(), migrations);
    error
}

// The fields are those of drizzle-kit/src/dialects/postgres/ddl.ts:110.
#[test]
fn the_snapshot_has_the_defaults_of_postgres() {
    let schema = Schema::new()
        .sequence(invoice_numbers().schema("billing"))
        .sequence(Sequence::new("countdown").increment(-1).cycle());
    assert_eq!(
        entries(&schema, "sequences"),
        [
            json!({
                "entityType": "sequences",
                "schema": "billing",
                "name": "invoice_numbers",
                "incrementBy": "1",
                "minValue": "1",
                "maxValue": "9223372036854775807",
                "startWith": "1",
                "cacheSize": 1,
                "cycle": false,
            }),
            json!({
                "entityType": "sequences",
                "schema": "public",
                "name": "countdown",
                "incrementBy": "-1",
                "minValue": "-9223372036854775808",
                "maxValue": "-1",
                "startWith": "-1",
                "cacheSize": 1,
                "cycle": true,
            }),
        ]
    );
    assert_eq!(field_of_entries(&schema, "schemas", "name"), ["billing"]);
}

#[test]
fn a_sequence_listed_twice_is_refused() {
    let twice = Schema::new()
        .sequence(invoice_numbers())
        .sequence(invoice_numbers().start_with(5))
        .sequence(invoice_numbers().schema("billing"));
    assert_eq!(
        error_of(&twice),
        "the schema cannot be migrated:\n- sequence `public.invoice_numbers` is listed twice"
    );
}

#[tokio::test]
async fn a_sequence_comes_before_the_table_that_uses_it_and_goes_after_it() {
    let both = Schema::new().table(invoices).sequence(invoice_numbers());
    assert_eq!(
        create(&both).await,
        [
            "CREATE SEQUENCE \"public\".\"invoice_numbers\" INCREMENT BY 1 MINVALUE 1 MAXVALUE 9223372036854775807 START WITH 1 CACHE 1;",
            "CREATE TABLE \"invoices\" (\n\t\"number\" bigint DEFAULT nextval('invoice_numbers') NOT NULL\n);\n",
        ]
    );
    assert_eq!(
        migrate(&both, &Schema::new().table(invoices_without_default)).await,
        [
            "ALTER TABLE \"invoices\" ALTER COLUMN \"number\" DROP DEFAULT;",
            "DROP SEQUENCE \"public\".\"invoice_numbers\";",
        ]
    );
}

#[tokio::test]
async fn a_postgres_schema_comes_and_goes_with_its_only_sequence() {
    let schema = Schema::new().sequence(invoice_numbers().schema("billing"));
    let statements = create(&schema).await;
    assert_eq!(statements[0], "CREATE SCHEMA \"billing\";\n");
    assert_eq!(statements.len(), 2);
    assert_eq!(
        migrate(&schema, &Schema::new()).await,
        [
            "DROP SEQUENCE \"billing\".\"invoice_numbers\";",
            "DROP SCHEMA \"billing\";\n",
        ]
    );
}

// Drizzle leaves out `NO CYCLE`, and Postgres then keeps the cycle.
#[tokio::test]
async fn a_sequence_can_stop_to_cycle() {
    let (statements, rows) = migrate_rows(
        &Schema::new().sequence(invoice_numbers().cycle()),
        &Schema::new().sequence(invoice_numbers()),
        "select nextval('invoice_numbers')",
        "select seqcycle from pg_sequence where seqrelid = 'invoice_numbers'::regclass",
    )
    .await;
    assert_eq!(
        statements,
        [
            "ALTER SEQUENCE \"invoice_numbers\" INCREMENT BY 1 MINVALUE 1 MAXVALUE 9223372036854775807 START WITH 1 CACHE 1 NO CYCLE;"
        ]
    );
    assert_eq!(rows, ["f"]);
}

#[tokio::test]
async fn a_renamed_sequence_continues_and_the_default_takes_its_new_name() {
    #[derive(Table)]
    #[table(name = "invoices", ident = renamed_invoices)]
    struct RenamedInvoice {
        #[column(default = sql!("nextval('bill_numbers')"))]
        number: i64,
    }

    let (statements, rows) = migrate_rows_with_renames(
        &Schema::new().table(invoices).sequence(invoice_numbers()),
        &Schema::new()
            .table(renamed_invoices)
            .sequence(Sequence::new("bill_numbers")),
        &[Rename::sequence("public.invoice_numbers", "bill_numbers")],
        "insert into invoices default values; insert into invoices default values",
        "insert into invoices default values returning number",
    )
    .await;
    assert_eq!(
        statements,
        [
            "ALTER SEQUENCE \"invoice_numbers\" RENAME TO \"bill_numbers\";",
            "ALTER TABLE \"invoices\" ALTER COLUMN \"number\" SET DEFAULT nextval('bill_numbers');",
        ]
    );
    assert_eq!(rows, ["3"]);
}

#[tokio::test]
async fn a_sequence_is_renamed_together_with_its_postgres_schema() {
    let mut history = History::start(&Schema::new().sequence(invoice_numbers().schema("billing")));
    assert_eq!(
        history.next(
            &Schema::new().sequence(Sequence::new("numbers").schema("accounting")),
            &[
                Rename::sequence("accounting.invoice_numbers", "numbers"),
                Rename::schema("billing", "accounting"),
            ],
        ),
        [
            "ALTER SCHEMA \"billing\" RENAME TO \"accounting\";\n",
            "ALTER SEQUENCE \"accounting\".\"invoice_numbers\" RENAME TO \"numbers\";",
        ]
    );
    history.run().await;
}

#[test]
fn generate_asks_whether_a_sequence_is_renamed_or_deleted() {
    let folder = Folder::new("generate_asks_whether_a_sequence_is_renamed");
    folder.generate(&Schema::new().sequence(invoice_numbers()), "create");
    let renamed = Schema::new().sequence(Sequence::new("bill_numbers"));

    let error = refused(&folder, &renamed, &[]);
    assert!(
        error.ends_with(
            "\n\nsequence `public.invoice_numbers` is gone:\
             \n  if renamed: --rename sequence public.invoice_numbers bill_numbers\
             \n  if deleted: --confirm-data-loss sequence public.invoice_numbers"
        ),
        "{error}"
    );

    let rename = [
        "--rename",
        "sequence",
        "public.invoice_numbers",
        "bill_numbers",
    ];
    assert!(folder.generate_next(&renamed, &rename).is_ok());
    assert_eq!(
        folder.sql(&folder.newest()),
        "ALTER SEQUENCE \"invoice_numbers\" RENAME TO \"bill_numbers\";"
    );
    assert_eq!(
        folder.snapshot(&folder.newest())["renames"],
        json!(["public.invoice_numbers->public.bill_numbers"])
    );
}

#[test]
fn the_question_names_the_new_postgres_schema_of_a_moved_sequence() {
    let folder = Folder::new("the_question_names_the_new_schema_of_a_sequence");
    folder.generate(&Schema::new().sequence(invoice_numbers()), "create");
    let moved = Schema::new().sequence(invoice_numbers().schema("billing"));
    let error = refused(&folder, &moved, &[]);
    assert!(
        error.contains(
            "if renamed: --rename sequence public.invoice_numbers billing.invoice_numbers\n"
        ),
        "{error}"
    );
}

#[test]
fn a_deleted_sequence_needs_a_confirmation_and_a_comment() {
    let folder = Folder::new("a_deleted_sequence_needs_a_confirmation");
    folder.generate(&Schema::new().sequence(invoice_numbers()), "create");
    let confirm = ["--confirm-data-loss", "sequence", "public.invoice_numbers"];
    assert!(folder.generate_next(&Schema::new(), &confirm).is_ok());
    assert_eq!(
        folder.sql(&folder.newest()),
        "-- Data loss: deletes the sequence, and with it the number that comes next.\n\
         DROP SEQUENCE \"public\".\"invoice_numbers\";"
    );
}

#[test]
fn a_removed_postgres_schema_stands_for_its_sequences() {
    let billing = Schema::new()
        .table(keep)
        .sequence(invoice_numbers().schema("billing"));
    let accounting = Schema::new().sequence(Sequence::new("other").schema("accounting"));

    let folder = Folder::new("a_removed_schema_stands_for_its_sequences");
    folder.generate(&billing, "create");
    let error = refused(&folder, &accounting, &[]);
    assert!(
        error.ends_with(
            "\n\nschema `billing` is gone:\
             \n  if renamed: --rename schema billing accounting\
             \n  if deleted: --confirm-data-loss schema billing"
        ),
        "{error}"
    );
    // The user already answers for a part of the schema, so the rest is asked one by one.
    let moves_out = [
        "--rename",
        "sequence",
        "billing.invoice_numbers",
        "accounting.other",
    ];
    let error = refused(&folder, &accounting, &moves_out);
    assert!(
        error.ends_with(
            "\n\ntable `billing.keep` is gone:\
             \n  if deleted: --confirm-data-loss table billing.keep"
        ),
        "{error}"
    );
    let confirm = ["--confirm-data-loss", "schema", "billing"];
    assert!(folder.generate_next(&accounting, &confirm).is_ok());
}

#[test]
fn a_wrong_rename_of_a_sequence_says_how_to_write_it() {
    let folder = Folder::new("a_wrong_rename_of_a_sequence");
    folder.generate(&Schema::new().sequence(invoice_numbers()), "create");
    let renamed = Schema::new().sequence(Sequence::new("bill_numbers"));
    assert_eq!(
        refused(
            &folder,
            &renamed,
            &["--rename", "sequence", "invoice_numbers", "bill_numbers"]
        ),
        "cannot rename sequence `invoice_numbers`: the last migration has no such sequence. \
         Write `schema.sequence`, with the new name of a renamed schema"
    );
}

// A renamed table keeps the name of its sequence, so Postgres refuses the new one.
#[test]
fn a_new_identity_column_cannot_take_the_sequence_name_of_a_renamed_table() {
    #[derive(Table)]
    #[table(name = "orders", ident = named_orders)]
    struct NamedOrder {
        #[column(generated_always_as_identity(name = "order_ids"))]
        id: i64,
    }

    let folder = Folder::new("a_new_identity_column_cannot_take_the_sequence_name");
    folder.generate(&Schema::new().table(orders), "create");
    let renamed = Schema::new().table(purchases);
    let rename = ["--rename", "table", "public.orders", "purchases"];
    assert!(folder.generate_next(&renamed, &rename).is_ok());

    let error = refused(&folder, &renamed.clone().table(orders), &[]);
    assert!(
        error.ends_with(
            "\n- the sequence `orders_id_seq` of column `public.orders.id`: \
             the sequence `orders_id_seq` of column `public.purchases.id` has this name. \
             Use `generated_always_as_identity(name = \"..\")`"
        ),
        "{error}"
    );
    assert!(
        folder
            .generate_next(&renamed.table(named_orders), &[])
            .is_ok()
    );
}

#[test]
fn a_plain_column_cannot_become_an_identity_with_a_taken_name() {
    #[derive(Table)]
    #[table(name = "orders", ident = plain_orders)]
    struct PlainOrder {
        id: i64,
    }
    #[derive(Table)]
    #[table(name = "orders", ident = orders_by_default)]
    struct OrderByDefault {
        #[column(generated_by_default_as_identity(name = "invoice_numbers"))]
        id: i64,
    }

    let folder = Folder::new("a_plain_column_cannot_become_an_identity");
    let first = Schema::new()
        .table(plain_orders)
        .sequence(invoice_numbers());
    folder.generate(&first, "create");

    let both = Schema::new()
        .table(orders_by_default)
        .sequence(invoice_numbers());
    let expected = "\n- the sequence `invoice_numbers` of column `public.orders.id`: \
                    sequence `public.invoice_numbers` has this name. \
                    Use `generated_by_default_as_identity(name = \"..\")`";
    let error = refused(&folder, &both, &[]);
    assert!(error.contains(expected), "{error}");

    // The old sequence is dropped last, so its name is not free yet.
    let without_the_old = Schema::new().table(orders_by_default);
    let confirm = ["--confirm-data-loss", "sequence", "public.invoice_numbers"];
    let error = refused(&folder, &without_the_old, &confirm);
    assert!(error.contains(expected), "{error}");
}

#[test]
fn a_new_sequence_cannot_take_a_name() {
    let folder = Folder::new("a_new_sequence_cannot_take_a_name");
    let first = Schema::new().table(orders);
    folder.generate(&first, "create");

    let with_name = |name| first.clone().sequence(Sequence::new(name));
    for (name, holder) in [
        ("orders", "table `public.orders`"),
        (
            "orders_id_seq",
            "the sequence `orders_id_seq` of column `public.orders.id`",
        ),
    ] {
        let error = refused(&folder, &with_name(name), &[]);
        let expected = format!(
            "\n- sequence `public.{name}`: {holder} has this name. Use `Sequence::new(\"..\")`"
        );
        assert!(error.ends_with(&expected), "{error}");
    }
    // The table goes, but only after the new sequence was created.
    let only_sequence = Schema::new().sequence(Sequence::new("orders"));
    let confirm = ["--confirm-data-loss", "table", "public.orders"];
    let error = refused(&folder, &only_sequence, &confirm);
    assert!(
        error.contains("table `public.orders` has this name"),
        "{error}"
    );
    // Another Postgres schema has names of its own.
    let in_billing = Schema::new()
        .table(orders)
        .sequence(Sequence::new("orders").schema("billing"));
    assert!(folder.generate_next(&in_billing, &[]).is_ok());
}

// Checked by hand on Postgres 17: `type "status" already exists`.
#[test]
fn a_new_sequence_cannot_take_the_name_of_an_enum() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "status")]
    enum Status {
        Open,
    }
    #[derive(Table)]
    #[table(name = "tickets")]
    struct Ticket {
        status: Status,
    }

    let folder = Folder::new("a_new_sequence_cannot_take_the_name_of_an_enum");
    let schema = Schema::new()
        .table(tickets)
        .sequence(Sequence::new("status"));
    let error = folder.generate_next(&schema, &[]).unwrap_err();
    assert!(
        error.contains("\n- sequence `public.status`: enum `public.status` has this name"),
        "{error}"
    );
}

// Postgres would create the key as `orders_pkey1` without an error.
#[test]
fn a_new_primary_key_cannot_take_the_name_of_a_sequence() {
    #[derive(Table)]
    #[table(name = "orders", ident = orders_with_key)]
    struct OrderWithKey {
        #[column(primary_key)]
        id: i64,
    }

    let folder = Folder::new("a_new_primary_key_cannot_take_the_name_of_a_sequence");
    let schema = Schema::new()
        .sequence(Sequence::new("orders_pkey"))
        .table(orders_with_key);
    let error = folder.generate_next(&schema, &[]).unwrap_err();
    assert!(
        error.contains(
            "\n- primary key `public.orders.orders_pkey`: \
             sequence `public.orders_pkey` has this name"
        ),
        "{error}"
    );
}

#[test]
fn check_lists_a_sequence_that_no_migration_has() {
    let folder = Folder::new("check_lists_a_sequence");
    folder.generate(&Schema::new().sequence(invoice_numbers()), "create");
    let changed = Schema::new()
        .sequence(invoice_numbers().cache(20))
        .sequence(Sequence::new("bill_numbers"));
    let error = folder.run(&changed, &["check"]).unwrap_err();
    assert!(
        error.ends_with(
            "\n- sequence `public.bill_numbers` is new\
             \n- sequence `public.invoice_numbers` is changed"
        ),
        "{error}"
    );
}

#[test]
fn a_merge_joins_two_sequences_but_not_two_changes_of_one() {
    let base = || Schema::new().sequence(invoice_numbers());
    let ours = || base().sequence(Sequence::new("ours"));
    let theirs = base().sequence(Sequence::new("theirs"));
    let (folder, _) = two_branches(
        "a_merge_joins_two_sequences",
        &base(),
        [&[(ours(), &[])], &[(theirs, &[])]],
    );
    let both = ours().sequence(Sequence::new("theirs"));
    folder.run(&both, &MERGE).unwrap();

    let changed = |cache| Schema::new().sequence(invoice_numbers().cache(cache));
    assert_refused(
        "a_merge_refuses_two_changes_of_a_sequence",
        &base(),
        [&[(changed(10), &[])], &[(changed(20), &[])]],
        &["sequence `public.invoice_numbers`, which both branches changed"],
    );
}
