//! [`migrate`]: runs the migrations that a database does not have yet, Drizzle's
//! `migrate` (`drizzle-orm/src/up-migrations/pg-program.ts`).
//!
//! The journal is a table in the database with a row for each migration that ran.
//! Each round of the loop in [`migrate_with`] is one transaction: it takes the
//! lock, reads the journal, and runs one migration. So an instance that waited
//! for the lock sees what the other one did, and the last round finds nothing.
//!
//! A migration without a transaction runs after that transaction, on the same
//! connection, which then holds the lock by itself.

use std::collections::HashMap;
use std::fmt::Write;
use std::time::Duration;

use mizzle::prelude::*;
use mizzle::{Identifier, Migration};
use sha2::{Digest, Sha256};
use tokio::time::sleep;

use crate::{Database, Error, Transaction, TransactionOptions};

/// Stands between two statements, as `generate` writes it. It is a comment, so
/// the file also runs as a whole, for example with `psql`.
const STATEMENT_BREAKPOINT: &str = "--> statement-breakpoint";

/// The first line of a migration that runs without a transaction, as in sqlx.
const NO_TRANSACTION: &str = "-- no-transaction";

/// The lock that an instance holds while it migrates, `drizzle` in ASCII. Every
/// journal has the same one, because two services can create the schema of their
/// journals at once.
const LOCK: i64 = 0x64_7269_7a7a_6c65;

/// How long an instance waits before it asks for the lock again.
const LOCK_PAUSE: Duration = Duration::from_millis(100);

/// Prepares a transaction for a migration.
///
/// - `statement_timeout` is for queries, and would stop a long migration.
/// - `generate` writes a backslash as it is, which needs
///   `standard_conforming_strings`.
const PREPARE_TRANSACTION: &str = "\
    set local statement_timeout = 0; \
    set local standard_conforming_strings = on";

/// Prepares a connection for a migration without a transaction: the settings of
/// [`PREPARE_TRANSACTION`] and of the transaction itself, and no `lock_timeout`.
/// `create index concurrently` waits for other transactions without blocking a
/// query, and a timeout would leave an invalid index behind.
const PREPARE_CONNECTION: &str = "\
    set statement_timeout = 0; \
    set standard_conforming_strings = on; \
    set lock_timeout = 0; \
    set session characteristics as transaction isolation level read committed, read write";

/// Runs the migrations that the database does not have yet, in the order of
/// their names. Call it before the service starts.
///
/// `migrations` is the list in the `mod.rs` that the command `generate` of
/// `mizzle-kit` writes.
///
/// ```no_run
/// use mizzle_postgres::{Database, MigrateError, migrate};
///
/// # mod migrations { pub const MIGRATIONS: &[mizzle::Migration] = &[]; }
/// // In `main.rs`, `mod migrations;` with the path of the written `mod.rs`.
/// use migrations::MIGRATIONS;
///
/// async fn start(db: &Database) -> Result<(), MigrateError> {
///     migrate(db, MIGRATIONS).await?;
///     // Start the server.
///     Ok(())
/// }
/// ```
///
/// The table `drizzle.__drizzle_migrations` lists the migrations that ran. A
/// migration in it that is not in `migrations` is ignored, so an older version
/// of the service still starts.
///
/// Each migration has its own transaction. When one fails, nothing of it is
/// saved, those before it stay, and those after it do not run. Do not write
/// `begin`, `commit` or `rollback` into a migration. One that ends the transaction
/// is an error, but a part of it can be saved.
///
/// Several instances can call this at the same time: one runs the migrations,
/// and the others wait for it. The wait has no limit, and `statement_timeout`
/// does not apply to a migration, but `lock_timeout` does.
///
/// # Without a transaction
///
/// `create index` blocks every write to its table until it is done. On a large
/// table, use `create index concurrently`, which Postgres refuses in a
/// transaction. Make `-- no-transaction` the first line of the `migration.sql`,
/// and write one statement below it:
///
/// ```sql
/// -- no-transaction
/// CREATE INDEX CONCURRENTLY "orders_status_index" ON "orders" ("status");
/// ```
///
/// Neither `statement_timeout` nor `lock_timeout` applies to it. The index waits
/// for every transaction that is open at that moment, so the service starts only
/// after the longest of them.
///
/// When such a migration fails, it is [`MigrateError::FailedWithoutTransaction`],
/// and a part of it can be saved. An index can be there and be invalid: Postgres
/// updates it, but no query uses it. Drop it, repair what the error says, and start
/// the service again. Do not write `if not exists`: the next start would keep the
/// invalid index, and count the migration as done.
///
/// When the program stops while the statement runs, Postgres can still finish it.
/// The next start then fails, because the index exists. Drop it here too, and let
/// the migration create it again.
///
/// # Panics
///
/// When it has to wait for another instance in a tokio runtime without a timer.
/// `#[tokio::main]` has one, and a runtime of your own needs `enable_time`.
pub async fn migrate(db: &Database, migrations: &[Migration]) -> Result<(), MigrateError> {
    migrate_with(db, migrations, &MigrateOptions::new()).await
}

/// [`migrate`] with another name for the table that lists the migrations.
///
/// ```no_run
/// use mizzle::Migration;
/// use mizzle_postgres::{Database, MigrateError, MigrateOptions, migrate_with};
///
/// async fn start(db: &Database, migrations: &[Migration]) -> Result<(), MigrateError> {
///     let options = MigrateOptions::new().migrations_schema("orders");
///     migrate_with(db, migrations, &options).await
/// }
/// ```
pub async fn migrate_with(
    db: &Database,
    migrations: &[Migration],
    options: &MigrateOptions,
) -> Result<(), MigrateError> {
    let mut migrations: Vec<&Migration> = migrations.iter().collect();
    migrations.sort_by_key(|migration| migration.name);
    if let Some(unnamed) = migrations.iter().find(|it| !starts_with_a_time(it.name)) {
        return Err(MigrateError::InvalidName {
            migration: unnamed.name.to_owned(),
        });
    }

    // In a stricter isolation level, an instance that waited for the lock would
    // read the journal as it was before.
    let transaction = TransactionOptions::read_committed().read_write();
    loop {
        let mut tx = db.begin_with(transaction.clone()).await?;
        if !try_lock(&tx).await? {
            // The next try needs a new transaction: `create index concurrently` in
            // the other instance waits for the end of this one.
            tx.rollback().await?;
            sleep(LOCK_PAUSE).await;
            continue;
        }
        tx.run(PREPARE_TRANSACTION).await?;
        let applied = options.read_or_create_journal(&tx).await?;
        let Some(migration) = first_pending(&migrations, &applied)? else {
            return Ok(tx.commit().await?);
        };
        // The migration can change settings, such as `search_path`. Neither the
        // next migration nor a query from the pool may get them.
        tx.close_connection_at_the_end();
        let name = || migration.name.to_owned();
        if runs_without_transaction(migration) {
            run_without_transaction(tx, migration, options)
                .await
                .map_err(|error| MigrateError::FailedWithoutTransaction {
                    migration: name(),
                    error,
                })?;
        } else {
            run_migration(tx, migration, options)
                .await
                .map_err(|error| MigrateError::Failed {
                    migration: name(),
                    error,
                })?;
        }
    }
}

/// Whether `name` starts with a time such as `20261224120000`, which the journal needs.
fn starts_with_a_time(name: &str) -> bool {
    let time = name.as_bytes().get(..14);
    time.is_some_and(|time| time.iter().all(u8::is_ascii_digit))
}

/// Takes the lock until the end of the transaction, or returns `false` when
/// another instance has it.
async fn try_lock(tx: &Transaction) -> Result<bool, Error> {
    // With the cast, Postgres cannot choose a function of another user for another type.
    let query = sql!("select pg_try_advisory_xact_lock({}::bigint)", LOCK);
    let (locked,) = tx.execute(query).rows().one().await?;
    Ok(locked)
}

/// The hash of each migration in the journal, by its name.
type AppliedHashes = HashMap<String, String>;

/// The first migration that is not in the journal. Fails when any migration was
/// edited after it ran.
fn first_pending<'a>(
    migrations: &[&'a Migration],
    applied: &AppliedHashes,
) -> Result<Option<&'a Migration>, MigrateError> {
    let mut pending = None;
    for migration in migrations {
        match applied.get(migration.name) {
            Some(hash) if *hash != hash_of(migration.sql) => {
                return Err(MigrateError::Edited {
                    migration: migration.name.to_owned(),
                });
            }
            Some(_) => {}
            None => pending = pending.or(Some(*migration)),
        }
    }
    Ok(pending)
}

/// Runs `migration`, adds it to the journal and commits.
async fn run_migration(
    tx: Transaction,
    migration: &Migration,
    options: &MigrateOptions,
) -> Result<(), Error> {
    let created_at = created_at(&tx, migration).await?;
    tx.run("savepoint mizzle_migration").await?;
    // One by one, so that an error names the statement that failed.
    for statement in statements(migration.sql) {
        tx.run(statement.trim()).await?;
    }
    // Fails when the migration ended the transaction with a `commit` or a `rollback`.
    tx.run("release savepoint mizzle_migration").await?;
    options.add_to_journal(&tx, migration, created_at).await?;
    tx.commit().await
}

/// The time in the name of the migration, in milliseconds. Fails when there is no such time,
/// so it is asked before the migration runs.
async fn created_at(tx: &Transaction, migration: &Migration) -> Result<i64, Error> {
    // With the cast of 1000, Postgres cannot choose an operator of another user.
    let query = sql!(
        "select (extract(epoch from (left(name, 8) || ' ' || substr(name, 9, 6))::timestamp) \
         * 1000::numeric)::bigint from (select {}::text as name) as migration",
        migration.name
    );
    let (created_at,) = tx.execute(query).rows().one().await?;
    Ok(created_at)
}

/// The parts of `sql` between the breakpoints. A breakpoint ends its line: one inside a text
/// does not count.
fn statements(sql: &str) -> Vec<String> {
    let mut statements = Vec::new();
    let mut current = String::new();
    for line in sql.split_inclusive('\n') {
        match line.trim_end().strip_suffix(STATEMENT_BREAKPOINT) {
            Some(end) => {
                current.push_str(end);
                statements.push(std::mem::take(&mut current));
            }
            None => current.push_str(line),
        }
    }
    statements.push(current);
    statements
}

fn runs_without_transaction(migration: &Migration) -> bool {
    let first_line = migration.sql.lines().next();
    first_line.is_some_and(|line| line.trim_end() == NO_TRANSACTION)
}

/// Ends the transaction, runs `migration` on its connection and adds it to the
/// journal.
async fn run_without_transaction(
    mut tx: Transaction,
    migration: &Migration,
    options: &MigrateOptions,
) -> Result<(), Error> {
    let created_at = created_at(&tx, migration).await?;
    // The transaction has this lock already, so there is no wait. Now the connection
    // has it too, until it gives it back or is closed.
    tx.execute(sql!("select pg_advisory_lock({}::bigint)", LOCK))
        .await?;
    tx.run(PREPARE_CONNECTION).await?;
    tx.commit_and_keep_connection().await?;
    let connection = tx;

    // In one message, because Postgres then saves several statements together or, as
    // `concurrently`, refuses them.
    connection.run(migration.sql.trim()).await?;
    options
        .add_to_journal(&connection, migration, created_at)
        .await?;

    // Postgres can need long to close the connection, and the next round would wait.
    connection
        .execute(sql!("select pg_advisory_unlock({}::bigint)", LOCK))
        .await?;
    Ok(())
}

/// The hash that Drizzle writes into the journal. Git can write `\r\n` on Windows, which is
/// not an edit.
fn hash_of(sql: &str) -> String {
    let mut hex = String::new();
    for byte in Sha256::digest(sql.replace("\r\n", "\n")) {
        // Writing to a `String` never fails.
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// Where [`migrate_with`] keeps the list of the migrations that ran.
///
/// Keep the names once a migration ran: with other names, the list is empty, and
/// every migration runs again.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use = "options do nothing until they are passed to `migrate_with`"]
pub struct MigrateOptions {
    schema: String,
    table: String,
}

impl Default for MigrateOptions {
    fn default() -> Self {
        Self {
            schema: "drizzle".to_owned(),
            table: "__drizzle_migrations".to_owned(),
        }
    }
}

impl MigrateOptions {
    /// Drizzle's table, `drizzle.__drizzle_migrations`.
    pub fn new() -> Self {
        Self::default()
    }

    /// The schema of the table, Drizzle's `migrationsSchema`. It is created when
    /// it does not exist.
    pub fn migrations_schema(mut self, schema: impl Into<String>) -> Self {
        self.schema = schema.into();
        self
    }

    /// The name of the table, Drizzle's `migrationsTable`.
    pub fn migrations_table(mut self, table: impl Into<String>) -> Self {
        self.table = table.into();
        self
    }

    fn quoted_schema(&self) -> Identifier {
        identifier(self.schema.as_str())
    }

    fn quoted_table(&self) -> Identifier {
        identifier(self.table.as_str())
    }

    async fn read_or_create_journal(&self, tx: &Transaction) -> Result<AppliedHashes, Error> {
        if !self.journal_exists(tx).await? {
            self.create_journal(tx).await?;
            return Ok(AppliedHashes::new());
        }
        let journal = sql!(
            "select name, hash from {}.{} where name is not null",
            self.quoted_schema(),
            self.quoted_table()
        );
        let rows: Vec<(String, String)> = tx.execute(journal).rows().await?;
        Ok(rows.into_iter().collect())
    }

    /// Asked first, because `create schema if not exists` needs the right to
    /// create a schema also when it exists.
    async fn journal_exists(&self, tx: &Transaction) -> Result<bool, Error> {
        let query = sql!(
            "select exists (select from pg_tables where schemaname = {} and tablename = {})",
            self.schema.as_str(),
            self.table.as_str()
        );
        let (exists,) = tx.execute(query).rows().one().await?;
        Ok(exists)
    }

    async fn create_journal(&self, tx: &Transaction) -> Result<(), Error> {
        let schema = self.quoted_schema();
        tx.execute(sql!("create schema if not exists {}", schema))
            .await?;
        let table = sql!(
            "create table {}.{} (
                id serial primary key,
                hash text not null,
                created_at bigint,
                name text,
                applied_at timestamp with time zone default now()
            )",
            self.quoted_schema(),
            self.quoted_table()
        );
        tx.execute(table).await?;
        Ok(())
    }

    async fn add_to_journal(
        &self,
        tx: &Transaction,
        migration: &Migration,
        created_at: i64,
    ) -> Result<(), Error> {
        let row = sql!(
            "insert into {}.{} (name, hash, created_at) values ({}, {}, {})",
            self.quoted_schema(),
            self.quoted_table(),
            migration.name,
            hash_of(migration.sql),
            created_at
        );
        tx.execute(row).await?;
        Ok(())
    }
}

/// Why [`migrate`] stopped.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum MigrateError {
    /// The list of the migrations that ran could not be read or created, or there
    /// was no connection.
    #[error("cannot read which migrations ran: {0}")]
    Journal(#[from] Error),
    /// The name of a migration does not start with its time, as the names that
    /// `generate` writes do. Nothing ran.
    #[error(
        "the name of migration `{migration}` does not start with a time such as `20261224120000`"
    )]
    InvalidName {
        /// The name of the migration.
        migration: String,
    },
    /// A migration that ran on this database has another text now. Nothing else
    /// ran after this was found.
    #[error(
        "migration `{migration}` was edited after it ran on this database: \
         restore its `migration.sql`, and write a new migration for the change"
    )]
    Edited {
        /// The name of the migration.
        migration: String,
    },
    /// A migration failed. The migrations before it are saved.
    #[error("migration `{migration}` failed, and its transaction was rolled back: {error}")]
    Failed {
        /// The name of the migration.
        migration: String,
        /// The error, with the statement that failed.
        error: Error,
    },
    /// A migration whose first line is `-- no-transaction` failed. The migrations
    /// before it are saved.
    ///
    /// A person has to look at the database: [`migrate`] says what can be left there.
    #[error(
        "migration `{migration}` failed. It runs without a transaction, so Postgres may have \
         saved a part of it, such as an invalid index. Undo that before you run it again: {error}"
    )]
    FailedWithoutTransaction {
        /// The name of the migration.
        migration: String,
        /// The error, with the SQL that failed.
        error: Error,
    },
}
