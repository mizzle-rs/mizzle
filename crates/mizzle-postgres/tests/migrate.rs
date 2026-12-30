//! `migrate`: which migrations run, in which order, and what is left behind on
//! the database and on the connections of the pool.
//!
//! A migration commits, and the journal has a fixed name, so tests cannot share
//! a database. Each one gets its own, which stays behind for a look after a
//! failure.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail the test loudly"
)]

mod common;

use std::time::Duration;

use common::{assert_postgres_error, pool_builder, test_config};
use mizzle::Migration;
use mizzle::prelude::*;
use mizzle_postgres::tokio_postgres::Config;
use mizzle_postgres::{Database, MigrateError, MigrateOptions, Transaction, migrate, migrate_with};

#[derive(Debug, PartialEq, Table)]
#[table(name = "users12")]
struct MigratedUser {
    id: i32,
    name: String,
    email: String,
}

/// Drizzle's folder `integration-tests/drizzle2/pg`. Both have the same time.
const DRIZZLE_MIGRATIONS: &[Migration] = &[
    Migration::new(
        "20230331141203_puzzling_flatman",
        r#"CREATE TABLE IF NOT EXISTS "all_columns" (
	"smallint" smallint,
	"smallint_def" smallint DEFAULT 10,
	"integer" integer,
	"integer_def" integer DEFAULT 10,
	"numeric" numeric,
	"numeric3" numeric,
	"numeric4" numeric(7, 7),
	"numeridef" numeric DEFAULT '100',
	"bigint" bigint,
	"bigintdef" bigint DEFAULT 100,
	"boolean" boolean,
	"boolean_def" boolean DEFAULT true,
	"text" text,
	"textdef" text DEFAULT 'text',
	"varchar" varchar,
	"varchardef" varchar DEFAULT 'text',
	"serial" serial NOT NULL,
	"bigserial" bigserial NOT NULL,
	"decimal" numeric(100, 2),
	"decimaldef" numeric(100, 2) DEFAULT '100.0',
	"doublePrecision" double precision,
	"doublePrecisiondef" double precision DEFAULT 100,
	"real" real,
	"realdef" real DEFAULT 100,
	"time2" time(6) with time zone,
	"timedefnow" time DEFAULT now(),
	"timestamp" timestamp,
	"timestamp2" timestamp (6) with time zone,
	"timestamp3" timestamp with time zone,
	"timestamp4" timestamp (4),
	"timestampdef" timestamp DEFAULT now(),
	"date" date,
	"datedef" date DEFAULT now(),
	"interval" interval,
	"intervaldef" interval DEFAULT '10 days'
);"#,
    ),
    Migration::new(
        "20230331141203_test",
        r#"CREATE TABLE IF NOT EXISTS "users12" (
	"id" serial PRIMARY KEY NOT NULL,
	"name" text NOT NULL,
	"email" text NOT NULL
);"#,
    ),
];

/// Three migrations that fail when they run twice or in another order.
const NUMBERS: &[Migration] = &[
    Migration::new(
        "20240101010101_create_numbers",
        "create table numbers (n integer);",
    ),
    Migration::new(
        "20240202020202_insert_one",
        "insert into numbers values (1);",
    ),
    Migration::new(
        "20240303030303_add_a_key",
        "insert into numbers values (2);\n--> statement-breakpoint\nalter table numbers add primary key (n);",
    ),
];

/// Creates an empty database named after the test.
async fn create_database(test_name: &str) -> Config {
    let name = format!("migrate_{test_name}");
    // Postgres would cut off a longer name, and two tests could then share it.
    assert!(name.len() <= 63, "`{name}` is too long for a database name");
    let client = pool_builder(test_config())
        .build()
        .expect("the pool settings are valid")
        .get()
        .await
        .expect("cannot connect: start Postgres with `mise run db:up`");
    // Two calls, because `create database` cannot share a message with another
    // statement.
    for sql in [
        format!("drop database if exists {name} with (force)"),
        format!("create database {name}"),
    ] {
        client.batch_execute(&sql).await.expect("setup SQL runs");
    }
    let mut config = test_config();
    config.dbname(&name);
    config
}

/// A database whose pool has one connection.
fn open(config: Config) -> Database {
    let pool = pool_builder(config).max_size(1).build();
    Database::new(pool.expect("the pool settings are valid"))
}

/// The single value that `query` returns, as text.
async fn text(db: &Database, query: &str) -> String {
    let rows: Vec<(String,)> = db
        .query_raw(&format!("select ({query})::text"), &[])
        .await
        .expect("the query runs");
    rows.into_iter().next().expect("one row").0
}

/// The names of the tables that match `pattern`, in any schema.
async fn tables_like(db: &Database, pattern: &str) -> String {
    text(
        db,
        &format!(
            "select coalesce(string_agg(tablename, ' '), '') from pg_tables \
             where tablename like '{pattern}'"
        ),
    )
    .await
}

/// The migrations in the journal, in the order in which they ran.
async fn applied(db: &Database) -> String {
    let journal = "drizzle.__drizzle_migrations";
    text(
        db,
        &format!("select coalesce(string_agg(name, ' ' order by id), '') from {journal}"),
    )
    .await
}

fn names(migrations: &[Migration]) -> String {
    let names: Vec<_> = migrations.iter().map(|migration| migration.name).collect();
    names.join(" ")
}

/// Checks that the tables of [`DRIZZLE_MIGRATIONS`] are there, and that `journal`
/// has a row for each migration.
async fn assert_migrated(db: &Database, journal: &str) {
    let row = PartialRow::new(users12)
        .set(users12.name, "John")
        .set(users12.email, "email");
    db.insert(users12).values(&row).await.unwrap();

    let john = MigratedUser {
        id: 1,
        name: "John".to_owned(),
        email: "email".to_owned(),
    };
    assert_eq!(db.select(()).from(users12).all().await.unwrap(), [john]);
    let count = text(db, &format!("select count(*) from {journal}")).await;
    assert_eq!(count, "2");
}

// node-postgres.test.ts:69
#[tokio::test]
async fn migrator_default_migration_strategy() {
    let db = open(create_database("default").await);

    migrate(&db, DRIZZLE_MIGRATIONS).await.unwrap();

    assert_migrated(&db, "drizzle.__drizzle_migrations").await;
}

// node-postgres.test.ts:87
#[tokio::test]
async fn migrator_migrate_with_custom_schema() {
    let db = open(create_database("custom_schema").await);

    let options = MigrateOptions::new().migrations_schema("My \"schema\"");
    migrate_with(&db, DRIZZLE_MIGRATIONS, &options)
        .await
        .unwrap();

    assert_migrated(&db, r#""My ""schema"""."__drizzle_migrations""#).await;
}

// node-postgres.test.ts:109
#[tokio::test]
async fn migrator_migrate_with_custom_table() {
    let db = open(create_database("custom_table").await);

    let options = MigrateOptions::new().migrations_table("My \"table\"");
    migrate_with(&db, DRIZZLE_MIGRATIONS, &options)
        .await
        .unwrap();

    assert_migrated(&db, r#"drizzle."My ""table""""#).await;
}

// node-postgres.test.ts:131
#[tokio::test]
async fn migrator_migrate_with_custom_table_and_custom_schema() {
    let db = open(create_database("custom_table_and_schema").await);

    let options = MigrateOptions::new()
        .migrations_schema("ops")
        .migrations_table("history");
    // Twice, because the second run has to find the same journal.
    for _ in 0..2 {
        migrate_with(&db, DRIZZLE_MIGRATIONS, &options)
            .await
            .unwrap();
    }

    assert_migrated(&db, "ops.history").await;
}

// node-postgres.test.ts:595
#[tokio::test]
async fn migrator_local_migration_is_unapplied_and_older_than_the_last_db_migration() {
    let db = open(create_database("older_than_the_last").await);
    let first = Migration::new(
        "20240101010101_initial",
        "CREATE TABLE \"migration_users\" (\n\"id\" serial PRIMARY KEY NOT NULL,\n\"name\" text NOT NULL,\n\"email\" text NOT NULL\n);",
    );
    let second = Migration::new(
        "20240202020202_second",
        "CREATE TABLE \"migration_users2\" (\n\"id\" serial PRIMARY KEY NOT NULL,\n\"name\" text NOT NULL,\n\"email\" text NOT NULL\n,\"age\" integer\n);",
    );
    let third = Migration::new(
        "20240303030303_third",
        r#"ALTER TABLE "migration_users" ADD COLUMN "age" integer;"#,
    );

    migrate(&db, &[first, third]).await.unwrap();
    assert_eq!(applied(&db).await, names(&[first, third]));

    migrate(&db, &[first, second, third]).await.unwrap();
    assert_eq!(applied(&db).await, names(&[first, third, second]));
    let insert = "insert into migration_users2 (name, email, age) values ('John', '', 30)";
    assert_eq!(db.execute_raw(insert, &[]).await.unwrap(), 1);
}

// effect-drizzle-postgres-http.test.ts:708. There nothing stays applied, because all
// migrations share one transaction (#124).
#[tokio::test]
async fn migrator_a_failing_migration_leaves_only_the_ones_before_it_applied() {
    let db = open(create_database("failing").await);
    let ok = Migration::new(
        "20240101010101_ok",
        r#"CREATE TABLE "mig_ok" ("id" integer);"#,
    );
    let bad = Migration::new(
        "20240202020202_bad",
        r#"CREATE TABLE "mig_new" ("id" integer);
--> statement-breakpoint
CREATE TABLE "mig_ok" ("id" integer);"#,
    );
    let later = Migration::new(
        "20240303030303_later",
        r#"CREATE TABLE "mig_later" ("id" integer);"#,
    );

    let error = migrate(&db, &[ok, bad, later]).await.unwrap_err();

    assert_eq!(
        error.to_string(),
        "migration `20240202020202_bad` failed, and its transaction was rolled back: relation \"mig_ok\" \
         already exists (failed query: CREATE TABLE \"mig_ok\" (\"id\" integer);)"
    );
    assert_eq!(applied(&db).await, ok.name);
    assert_eq!(tables_like(&db, "mig%").await, "mig_ok");
}

#[tokio::test]
async fn a_migration_runs_once_and_in_the_order_of_the_names() {
    let db = open(create_database("order_of_names").await);
    let reversed: Vec<_> = NUMBERS.iter().rev().copied().collect();

    migrate(&db, &reversed).await.unwrap();
    migrate(&db, &reversed).await.unwrap();

    assert_eq!(applied(&db).await, names(NUMBERS));
    assert_eq!(text(&db, "select count(*) from numbers").await, "2");
}

// `generate --merge` writes such a file.
#[tokio::test]
async fn a_migration_with_only_a_comment_is_saved_as_applied() {
    let db = open(create_database("only_a_comment").await);
    let merge = Migration::new(
        "20240404040404_merge",
        "-- Joins the migrations of several git branches. There is no SQL to run. --\n",
    );
    let migrations = [NUMBERS, &[merge]].concat();

    migrate(&db, &migrations).await.unwrap();
    migrate(&db, &migrations).await.unwrap();

    assert_eq!(applied(&db).await, names(&migrations));
}

#[tokio::test]
async fn the_journal_has_the_columns_and_values_of_drizzle() {
    let mut config = create_database("journal").await;
    // The time in the name is in UTC, whatever the time zone of the connection.
    config.options("-c timezone=America/New_York");
    let db = open(config);

    migrate(&db, &NUMBERS[..1]).await.unwrap();

    let row = "select id || ' ' || name || ' ' || created_at || ' ' || (applied_at is not null) \
               from drizzle.__drizzle_migrations";
    assert_eq!(
        text(&db, row).await,
        "1 20240101010101_create_numbers 1704070861000 true"
    );
    let same_hash = "select hash = encode(sha256('create table numbers (n integer);'), 'hex') \
                     from drizzle.__drizzle_migrations";
    assert_eq!(text(&db, same_hash).await, "true");
}

#[tokio::test]
async fn a_migration_that_was_edited_after_it_ran_stops_the_others() {
    let db = open(create_database("edited").await);
    migrate(&db, &NUMBERS[..2]).await.unwrap();
    let edited = Migration::new(NUMBERS[1].name, "insert into numbers values (11);");

    let error = migrate(&db, &[NUMBERS[0], edited, NUMBERS[2]])
        .await
        .unwrap_err();

    assert!(
        matches!(&error, MigrateError::Edited { migration } if migration == edited.name),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        "migration `20240202020202_insert_one` was edited after it ran on this database: restore \
         its `migration.sql`, and write a new migration for the change"
    );
    assert_eq!(applied(&db).await, names(&NUMBERS[..2]));
}

/// An older version of the service must start after a rollback.
#[tokio::test]
async fn a_migration_that_the_binary_does_not_know_is_ignored() {
    let db = open(create_database("unknown").await);
    migrate(&db, NUMBERS).await.unwrap();

    migrate(&db, &NUMBERS[..1]).await.unwrap();

    assert_eq!(applied(&db).await, names(NUMBERS));
}

#[tokio::test]
async fn eight_instances_at_once_run_each_migration_once() {
    let config = create_database("eight_instances").await;

    let instances: Vec<_> = (0..8)
        .map(|_| {
            let db = open(config.clone());
            tokio::spawn(async move { migrate(&db, NUMBERS).await })
        })
        .collect();
    for instance in instances {
        instance.await.unwrap().unwrap();
    }

    assert_eq!(applied(&open(config)).await, names(NUMBERS));
}

/// Two instances run a migration that is slower than every timeout: one runs it,
/// and the other waits for the lock.
#[tokio::test]
async fn timeouts_of_the_connection_do_not_stop_a_migration_or_the_wait_for_it() {
    let mut config = create_database("timeouts").await;
    config.options("-c statement_timeout=200ms -c lock_timeout=200ms");
    let slow = [Migration::new(
        "20240101010101_slow",
        "create table slow (n integer); select pg_sleep(0.6);",
    )];

    let (first, second) = (open(config.clone()), open(config));
    let (first, second) = tokio::join!(migrate(&first, &slow), migrate(&second, &slow));

    first.unwrap();
    second.unwrap();
}

/// Only the wait for other instances has no limit: a migration that waits for a
/// table blocks every later query on it.
#[tokio::test]
async fn lock_timeout_of_the_connection_applies_inside_a_migration() {
    let mut config = create_database("lock_timeout").await;
    let other = open(config.clone());
    migrate(&other, &NUMBERS[..2]).await.unwrap();
    let tx = other.begin().await.unwrap();
    tx.execute_raw("lock table numbers", &[]).await.unwrap();

    config.options("-c lock_timeout=100ms");
    let db = open(config);
    let run = tokio::time::timeout(Duration::from_secs(5), migrate(&db, NUMBERS)).await;

    let Ok(Err(MigrateError::Failed { migration, error })) = run else {
        unreachable!("the table is locked: {run:?}");
    };
    assert_eq!(migration, NUMBERS[2].name);
    assert_postgres_error(error, "canceling statement due to lock timeout");
}

/// A stricter isolation level would read the journal as it was before the wait.
#[tokio::test]
async fn an_instance_that_waited_sees_the_migrations_of_the_other() {
    let mut config = create_database("isolation_level").await;
    config.options(
        "-c default_transaction_isolation=serializable -c default_transaction_read_only=on",
    );
    let slow = [Migration::new(
        "20240101010101_slow",
        "create table slow (n integer); select pg_sleep(0.3);",
    )];

    let (first, second) = (open(config.clone()), open(config));
    let (first, second) = tokio::join!(migrate(&first, &slow), migrate(&second, &slow));

    first.unwrap();
    second.unwrap();
}

/// `pg_dump` writes such a line at the top of its SQL.
#[tokio::test]
async fn a_setting_of_a_migration_reaches_neither_the_next_one_nor_the_pool() {
    let db = open(create_database("settings").await);
    let empties_search_path = Migration::new(
        "20240101010101_from_pg_dump",
        "select pg_catalog.set_config('search_path', '', false);",
    );

    let next = Migration::new(
        "20240202020202_create_users",
        "create table users (id integer);",
    );

    migrate(&db, &[empties_search_path, next]).await.unwrap();
    assert_eq!(tables_like(&db, "users").await, "users");

    let last = Migration::new("20240303030303_from_pg_dump", empties_search_path.sql);
    migrate(&db, &[last]).await.unwrap();
    let search_path = "select current_setting('search_path')";
    assert_eq!(text(&db, search_path).await, r#""$user", public"#);
}

#[tokio::test]
async fn a_migration_can_use_an_enum_label_that_an_earlier_one_added() {
    let db = open(create_database("enum_label").await);
    let migrations = [
        Migration::new(
            "20240101010101_create_mood",
            "create type mood as enum ('ok');",
        ),
        Migration::new(
            "20240202020202_add_happy",
            "alter type mood add value 'happy';",
        ),
        Migration::new(
            "20240303030303_use_happy",
            "create table moods (mood mood default 'happy'); insert into moods values ('happy');",
        ),
    ];

    migrate(&db, &migrations).await.unwrap();

    assert_eq!(text(&db, "select mood from moods").await, "happy");
}

/// `generate` writes a backslash in a default as it is (#126).
#[tokio::test]
async fn a_backslash_in_a_migration_is_a_backslash() {
    let mut config = create_database("backslash").await;
    config.options("-c standard_conforming_strings=off");
    let db = open(config);
    let migrations = [Migration::new(
        "20240101010101_create_paths",
        r"create table paths (path text default 'C:\new'); insert into paths default values;",
    )];

    migrate(&db, &migrations).await.unwrap();

    assert_eq!(text(&db, "select path from paths").await, r"C:\new");
}

/// A restart with nothing to do should not cost the pool a connection.
#[tokio::test]
async fn a_run_without_pending_migrations_keeps_its_connection() {
    let db = open(create_database("nothing_pending").await);
    migrate(&db, NUMBERS).await.unwrap();
    let before = text(&db, "select pg_backend_pid()").await;

    migrate(&db, NUMBERS).await.unwrap();

    assert_eq!(text(&db, "select pg_backend_pid()").await, before);
}

/// A timeout around the startup drops the future.
#[tokio::test]
async fn a_dropped_run_saves_nothing_of_the_migration() {
    let db = open(create_database("dropped").await);
    let slow = [Migration::new(
        "20240101010101_slow",
        "create table slow (n integer);\n--> statement-breakpoint\nselect pg_sleep(30);",
    )];

    let run = tokio::time::timeout(Duration::from_secs(1), migrate(&db, &slow)).await;

    assert!(run.is_err(), "the migration still runs");
    let tables = tokio::time::timeout(Duration::from_secs(5), tables_like(&db, "slow")).await;
    assert_eq!(tables.expect("the next query does not wait"), "");
}

/// Follows [`NUMBERS`]. Postgres refuses this statement in a transaction.
const CONCURRENT_INDEX: Migration = Migration::new(
    "20240404040404_index_numbers",
    // The line ends of a checkout on Windows.
    "-- no-transaction\r\ncreate unique index concurrently numbers_index on numbers (n);\r\n",
);

/// `true` or `false` for an index that is there, and an empty text for none.
/// Postgres does not use an index that is not valid.
async fn numbers_index_is_valid(db: &Database) -> String {
    let index = "select indisvalid from pg_index where indexrelid = to_regclass('numbers_index')";
    text(db, &format!("select coalesce(({index})::text, '')")).await
}

/// A transaction that wrote to `numbers`. `create index concurrently` waits for its end.
async fn write_to_numbers(db: &Database) -> Transaction {
    let tx = db.begin().await.unwrap();
    tx.execute_raw("insert into numbers values (100)", &[])
        .await
        .unwrap();
    tx
}

#[tokio::test]
async fn a_migration_without_a_transaction_creates_an_index_concurrently() {
    let db = open(create_database("concurrent_index").await);
    let after = Migration::new(
        "20240505050505_insert_three",
        "insert into numbers values (3);",
    );
    let migrations = [NUMBERS, &[CONCURRENT_INDEX, after]].concat();

    migrate(&db, &migrations).await.unwrap();
    migrate(&db, &migrations).await.unwrap();

    assert_eq!(applied(&db).await, names(&migrations));
    assert_eq!(numbers_index_is_valid(&db).await, "true");
}

/// Postgres can need long to close a connection. Here it has to drop the temporary
/// function and its trigger, and waits for the reader of `numbers`.
#[tokio::test]
async fn a_migration_without_a_transaction_gives_the_lock_back_before_its_connection_closes() {
    let config = create_database("no_transaction_unlocks").await;
    let (db, other) = (open(config.clone()), open(config));
    migrate(&other, NUMBERS).await.unwrap();
    let reader = other.begin().await.unwrap();
    reader
        .execute_raw("select from numbers", &[])
        .await
        .unwrap();
    let slow_to_close = Migration::new(
        "20240404040404_temporary_function",
        "-- no-transaction\n\
              create function pg_temp.nothing() returns trigger language plpgsql \
              as 'begin return null; end';\n\
              create trigger nothing after insert on numbers execute function pg_temp.nothing();",
    );
    let migrations = [NUMBERS, &[slow_to_close]].concat();

    let run = tokio::time::timeout(Duration::from_secs(5), migrate(&db, &migrations)).await;

    run.expect("the next round gets the lock").unwrap();
    reader.rollback().await.unwrap();
    assert_eq!(applied(&db).await, names(&migrations));
}

/// `create index concurrently` waits for every transaction that has read something,
/// so an instance that waits for its turn in a transaction would block it.
#[tokio::test]
async fn instances_that_wait_do_not_block_a_concurrent_index() {
    let config = create_database("concurrent_index_instances").await;
    let migrations = [NUMBERS, &[CONCURRENT_INDEX]].concat();
    let other = open(config.clone());
    migrate(&other, NUMBERS).await.unwrap();
    let writer = write_to_numbers(&other).await;

    let instances: Vec<_> = (0..8)
        .map(|_| {
            let (db, migrations) = (open(config.clone()), migrations.clone());
            tokio::spawn(async move { migrate(&db, &migrations).await })
        })
        .collect();
    // All of them have started when the index can go on.
    tokio::time::sleep(Duration::from_millis(500)).await;
    writer.commit().await.unwrap();

    for instance in instances {
        let run = tokio::time::timeout(Duration::from_secs(10), instance).await;
        run.expect("no instance waits forever").unwrap().unwrap();
    }
    assert_eq!(applied(&other).await, names(&migrations));
    assert_eq!(numbers_index_is_valid(&other).await, "true");
}

/// Here a `lock_timeout` would leave an invalid index behind, and the wait blocks
/// nobody.
#[tokio::test]
async fn settings_of_the_connection_do_not_stop_a_migration_without_a_transaction() {
    let mut config = create_database("concurrent_index_settings").await;
    let other = open(config.clone());
    migrate(&other, NUMBERS).await.unwrap();
    let writer = write_to_numbers(&other).await;

    config.options(
        "-c statement_timeout=200ms -c lock_timeout=200ms \
         -c default_transaction_isolation=serializable -c default_transaction_read_only=on",
    );
    let db = open(config);
    let migrations = [NUMBERS, &[CONCURRENT_INDEX]].concat();
    let (run, ()) = tokio::join!(migrate(&db, &migrations), async {
        tokio::time::sleep(Duration::from_millis(600)).await;
        writer.commit().await.unwrap();
    });

    run.unwrap();
    // The pool gets none of the settings of the migration.
    let settings = "select current_setting('statement_timeout') || ' ' \
                    || current_setting('lock_timeout') || ' ' \
                    || current_setting('default_transaction_read_only')";
    assert_eq!(text(&db, settings).await, "200ms 200ms on");
}

#[tokio::test]
async fn a_concurrent_index_that_fails_is_reported_until_somebody_drops_it() {
    let db = open(create_database("concurrent_index_fails").await);
    let same_number = Migration::new(
        "20240303040404_insert_one_again",
        "alter table numbers drop constraint numbers_pkey; insert into numbers values (1);",
    );
    let later = Migration::new("20240505050505_later", "create table later (n integer);");
    let before = [NUMBERS, &[same_number]].concat();
    let migrations = [before.as_slice(), &[CONCURRENT_INDEX, later]].concat();

    let error = migrate(&db, &migrations).await.unwrap_err();

    assert!(
        matches!(&error, MigrateError::FailedWithoutTransaction { migration, .. }
            if migration == CONCURRENT_INDEX.name),
        "{error:?}"
    );
    let message = error.to_string();
    assert!(
        message.starts_with(
            "migration `20240404040404_index_numbers` failed. It runs without a transaction, so \
             Postgres may have saved a part of it, such as an invalid index. Undo that before \
             you run it again: could not create unique index \"numbers_index\""
        ),
        "{message}"
    );
    assert_eq!(applied(&db).await, names(&before));
    assert_eq!(tables_like(&db, "later").await, "");
    assert_eq!(numbers_index_is_valid(&db).await, "false");

    // Without a person, the next start fails too.
    let error = migrate(&db, &migrations).await.unwrap_err();
    let MigrateError::FailedWithoutTransaction { error, .. } = error else {
        unreachable!("the index is still there: {error:?}");
    };
    assert_postgres_error(error, "relation \"numbers_index\" already exists");

    for repair in [
        "drop index numbers_index",
        "delete from numbers where ctid = (select max(ctid) from numbers)",
    ] {
        db.execute_raw(repair, &[]).await.unwrap();
    }
    migrate(&db, &migrations).await.unwrap();
    assert_eq!(applied(&db).await, names(&migrations));
    assert_eq!(numbers_index_is_valid(&db).await, "true");
}

/// Otherwise a failure could leave half of the file applied.
#[tokio::test]
async fn several_statements_without_a_transaction_save_nothing() {
    let db = open(create_database("no_transaction_statements").await);
    let index = "create index concurrently first_index on first (n);";
    for separator in ["\n", "\n--> statement-breakpoint\n"] {
        let sql =
            format!("-- no-transaction\ncreate table first (n integer);{separator}{index}").leak();
        let migration = Migration::new("20240101010101_two_statements", sql);

        let error = migrate(&db, &[migration]).await.unwrap_err();

        let MigrateError::FailedWithoutTransaction { error, .. } = error else {
            unreachable!("two statements run as one transaction: {error:?}");
        };
        assert_postgres_error(
            error,
            "CREATE INDEX CONCURRENTLY cannot run inside a transaction block",
        );
        assert_eq!(tables_like(&db, "first").await, "");
    }
}

#[tokio::test]
async fn no_transaction_counts_only_as_the_whole_first_line() {
    let db = open(create_database("no_transaction_first_line").await);
    migrate(&db, NUMBERS).await.unwrap();

    for start in [
        "-- A comment\n-- no-transaction\n",
        "-- no-transaction: slow\n",
    ] {
        let index = "create index concurrently numbers_index on numbers (n);";
        let migration = Migration::new(CONCURRENT_INDEX.name, format!("{start}{index}").leak());

        let error = migrate(&db, &[migration]).await.unwrap_err();

        assert!(matches!(error, MigrateError::Failed { .. }), "{error:?}");
        assert_eq!(numbers_index_is_valid(&db).await, "");
    }
}

/// Postgres goes on with the statement when the program stops, for example because
/// a deploy ran out of time.
#[tokio::test]
async fn the_next_run_waits_for_the_index_of_a_dropped_one() {
    let config = create_database("concurrent_index_dropped").await;
    let (db, other) = (open(config.clone()), open(config));
    migrate(&other, NUMBERS).await.unwrap();
    let writer = write_to_numbers(&other).await;
    let migrations = [NUMBERS, &[CONCURRENT_INDEX]].concat();

    let half_second = Duration::from_millis(500);
    let dropped = tokio::time::timeout(half_second, migrate(&db, &migrations)).await;
    assert!(dropped.is_err(), "the index waits for the writer");
    let next = tokio::time::timeout(Duration::from_secs(10), migrate(&db, &migrations));
    let (next, ()) = tokio::join!(next, async {
        tokio::time::sleep(half_second).await;
        writer.commit().await.unwrap();
    });

    // The index is finished, but nothing wrote that into the journal.
    let Ok(Err(MigrateError::FailedWithoutTransaction { error, .. })) = next else {
        unreachable!("the statement ran a second time: {next:?}");
    };
    assert_postgres_error(error, "relation \"numbers_index\" already exists");
    assert_eq!(numbers_index_is_valid(&other).await, "true");
}

/// Git on Windows can check the same file out with other line ends.
#[tokio::test]
async fn other_line_ends_are_not_an_edit() {
    let db = open(create_database("line_ends").await);
    let name = "20240101010101_create_lines";
    let unix = Migration::new(name, "create table lines (\n  n integer\n);\n");
    let windows = Migration::new(name, "create table lines (\r\n  n integer\r\n);\r\n");

    migrate(&db, &[windows]).await.unwrap();
    migrate(&db, &[unix]).await.unwrap();
    migrate(&db, &[windows]).await.unwrap();

    assert_eq!(applied(&db).await, name);
}

/// Without a transaction its SQL would be saved, and the journal would refuse the name.
#[tokio::test]
async fn a_name_without_a_time_is_refused_before_anything_runs() {
    let db = open(create_database("name_without_a_time").await);
    let first = NUMBERS[0];

    for name in ["create_users", "2024_create_users", ""] {
        let unnamed = Migration::new(name, "-- no-transaction\ncreate table users (id integer);");
        let error = migrate(&db, &[first, unnamed]).await.unwrap_err();

        assert!(
            matches!(&error, MigrateError::InvalidName { migration } if migration == name),
            "{error:?}"
        );
        assert_eq!(tables_like(&db, "users").await, "");
        assert_eq!(tables_like(&db, "numbers").await, "");
    }
}

#[tokio::test]
async fn a_breakpoint_inside_a_text_does_not_split_the_statement() {
    let db = open(create_database("breakpoint_in_a_text").await);
    let migration = Migration::new(
        "20240101010101_create_notes",
        "create table notes (note text default 'a --> statement-breakpoint b');\
         --> statement-breakpoint\r\ninsert into notes default values;",
    );

    migrate(&db, &[migration]).await.unwrap();

    let note = text(&db, "select note from notes").await;
    assert_eq!(note, "a --> statement-breakpoint b");
}

#[tokio::test]
async fn a_space_after_no_transaction_does_not_matter() {
    let db = open(create_database("no_transaction_with_a_space").await);
    migrate(&db, NUMBERS).await.unwrap();
    let index = Migration::new(
        CONCURRENT_INDEX.name,
        "-- no-transaction \ncreate index concurrently numbers_index on numbers (n);",
    );

    migrate(&db, &[index]).await.unwrap();

    assert_eq!(numbers_index_is_valid(&db).await, "true");
}

/// Otherwise a second instance could run the migration at the same time, or the journal would
/// have a migration that was rolled back.
#[tokio::test]
async fn a_migration_that_ends_its_transaction_fails() {
    let db = open(create_database("ends_its_transaction").await);

    for end in ["commit", "rollback"] {
        let sql = format!("create table {end}s (n integer);\n--> statement-breakpoint\n{end};");
        let migration = Migration::new("20240101010101_create", sql.leak());
        let error = migrate(&db, &[migration]).await.unwrap_err();

        assert!(matches!(error, MigrateError::Failed { .. }), "{error:?}");
        assert_eq!(applied(&db).await, "");
    }
}

/// The index would be there, and the journal would refuse the name.
#[tokio::test]
async fn a_time_that_does_not_exist_is_refused_before_the_migration_runs() {
    let db = open(create_database("time_that_does_not_exist").await);
    let sql = "-- no-transaction\ncreate table users (id integer);";
    let migration = Migration::new("00000000000000_create_users", sql);

    let error = migrate(&db, &[migration]).await.unwrap_err();

    assert!(error.to_string().contains("out of range"), "{error}");
    assert_eq!(tables_like(&db, "users").await, "");
}

/// Postgres prefers a function and an operator whose types fit exactly, in any schema.
#[tokio::test]
async fn the_journal_uses_no_function_or_operator_of_another_user() {
    let db = open(create_database("foreign_functions").await);
    for sql in [
        "create function public.pg_try_advisory_xact_lock(text) returns boolean \
         language sql as 'select 1 / 0 = 0'",
        "create function public.times(numeric, integer) returns numeric \
         language sql as 'select 1 / 0::numeric'",
        "create operator public.* (leftarg = numeric, rightarg = integer, function = public.times)",
    ] {
        db.execute_raw(sql, &[]).await.unwrap();
    }

    migrate(&db, NUMBERS).await.unwrap();
}
