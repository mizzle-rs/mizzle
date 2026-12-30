//! Generates the migration between two schemas and runs it on the test database,
//! as Drizzle's tests do with `diff` and `push`. Needs the database from
//! `mise run db:up` and `DATABASE_URL` from `mise.toml`.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers fail the test loudly"
)]

use mizzle::Schema;
use mizzle_kit::{Rename, Snapshot};
use tokio_postgres::{Client, NoTls, SimpleQueryMessage};

/// The statements that lead from `from` to `to`, after Postgres ran them on the
/// tables of `from`. A migration from `to` to itself must be empty.
pub async fn migrate(from: &Schema, to: &Schema) -> Vec<String> {
    let from = snapshot(from);
    let to = snapshot(to);
    let setup = from.statements_since(&snapshot(&Schema::new()));
    let statements = to.statements_since(&from);
    assert_eq!(to.statements_since(&to), Vec::<String>::new());

    run(&[setup, statements.clone()].concat()).await;
    statements
}

/// The statements that lead from `from` to `to`, and the first column of each row that
/// `query` finds after them. `insert` fills the tables of `from`.
#[allow(dead_code, reason = "not every test file uses it")]
pub async fn migrate_rows(
    from: &Schema,
    to: &Schema,
    insert: &str,
    query: &str,
) -> (Vec<String>, Vec<String>) {
    migrate_rows_with_renames(from, to, &[], insert, query).await
}

/// [`migrate_rows`] with `renames`.
#[allow(dead_code, reason = "not every test file uses it")]
pub async fn migrate_rows_with_renames(
    from: &Schema,
    to: &Schema,
    renames: &[Rename],
    insert: &str,
    query: &str,
) -> (Vec<String>, Vec<String>) {
    let mut history = History::start(from);
    let setup = history.statements.clone();
    let statements = history.next(to, renames);

    let client = begin().await;
    prepare(&client, &[setup.clone(), statements.clone()].concat()).await;
    execute(&client, &setup).await;
    execute(&client, &[insert.to_owned()]).await;
    execute(&client, &statements).await;
    let messages = client.simple_query(query).await.unwrap();
    client.batch_execute("rollback").await.unwrap();

    let rows = messages.iter().filter_map(|message| match message {
        SimpleQueryMessage::Row(row) => Some(row.get(0).unwrap_or("null").to_owned()),
        _ => None,
    });
    (statements, rows.collect())
}

/// The statements that lead from `from` to `to`, for SQL that Postgres would refuse.
#[allow(dead_code, reason = "not every test file uses it")]
pub fn statements(from: &Schema, to: &Schema) -> Vec<String> {
    snapshot(to).statements_since(&snapshot(from))
}

/// The statements that lead from `from` to `to` with `renames`, after Postgres ran them
/// on the tables of `from`.
#[allow(dead_code, reason = "not every test file uses it")]
pub async fn migrate_with_renames(from: &Schema, to: &Schema, renames: &[Rename]) -> Vec<String> {
    let mut history = History::start(from);
    let statements = history.next(to, renames);
    history.run().await;
    statements
}

/// Several migrations, one after another.
pub struct History {
    newest: Snapshot,
    statements: Vec<String>,
}

#[allow(dead_code, reason = "not every test file uses it")]
impl History {
    /// The first migration creates `schema`.
    pub fn start(schema: &Schema) -> Self {
        let mut history = Self {
            newest: snapshot(&Schema::new()),
            statements: Vec::new(),
        };
        history.next(schema, &[]);
        history
    }

    /// The statements of the next migration, which leads to `schema`. One more migration
    /// to the same schema must be empty.
    pub fn next(&mut self, schema: &Schema, renames: &[Rename]) -> Vec<String> {
        let next = snapshot(schema).after(&self.newest, renames).unwrap();
        let statements = next.statements_since(&self.newest);
        assert_eq!(
            snapshot(schema).statements_since(&next),
            Vec::<String>::new()
        );
        self.statements.extend(statements.clone());
        self.newest = next;
        statements
    }

    /// Runs all migrations on Postgres.
    pub async fn run(self) {
        run(&self.statements).await;
    }
}

/// The statements that create the tables of `to`, after Postgres ran them.
#[allow(dead_code, reason = "not every test file uses it")]
pub async fn create(to: &Schema) -> Vec<String> {
    migrate(&Schema::new(), to).await
}

pub fn snapshot(schema: &Schema) -> Snapshot {
    Snapshot::new(schema, "an-id", ["the-id-before"]).unwrap()
}

/// Runs `statements` in a transaction that never commits.
pub async fn run(statements: &[String]) {
    let client = begin().await;
    prepare(&client, statements).await;
    execute(&client, statements).await;
    client.batch_execute("rollback").await.unwrap();
}

/// Runs each migration in a transaction of its own that commits, as `migrate` does. Drops
/// `schemas` before and after, which must hold everything that the migrations create.
#[allow(dead_code, reason = "not every test file uses it")]
pub async fn commit_each(migrations: &[String], schemas: &[&str]) {
    let client = connect().await;
    let clean_up = format!("drop schema if exists {} cascade", schemas.join(", "));
    client.batch_execute(&clean_up).await.unwrap();
    for migration in migrations {
        client.batch_execute("begin").await.unwrap();
        execute(&client, std::slice::from_ref(migration)).await;
        client.batch_execute("commit").await.unwrap();
    }
    client.batch_execute(&clean_up).await.unwrap();
}

/// Creates what `statements` need and no migration creates.
async fn prepare(client: &Client, statements: &[String]) {
    leave_temporary_schema_if_needed(client, statements).await;
    if statements.iter().any(|sql| sql.contains("drizzle_heap")) {
        let sql = "create access method drizzle_heap type table handler heap_tableam_handler";
        client.batch_execute(sql).await.unwrap();
    }
}

/// Leaves the temporary schema, out of which Postgres moves no table, and which is not the
/// `public` that Drizzle writes in front of a new sequence. A materialized view cannot read
/// temporary tables, so it gets a schema that no other test sees.
///
/// Tests in `public` run one after another. Two that create the same tables and schemas in
/// different orders would wait for each other.
async fn leave_temporary_schema_if_needed(client: &Client, statements: &[String]) {
    let needs_public = |sql: &String| sql.contains("SET SCHEMA") || sql.contains("\"public\".");
    let needs_stored_tables = |sql: &String| sql.contains("MATERIALIZED VIEW");
    let search_path = if statements.iter().any(needs_public) {
        "set local search_path to public; \
         select pg_advisory_xact_lock(hashtext('tests of the kit in public'))"
    } else if statements.iter().any(needs_stored_tables) {
        "create schema only_in_this_transaction; \
         set local search_path to only_in_this_transaction"
    } else {
        return;
    };
    client.batch_execute(search_path).await.unwrap();
}

/// A connection with an open transaction. Tables without a schema are temporary, so
/// tests can use the same names at the same time.
async fn begin() -> Client {
    let client = connect().await;
    client
        .batch_execute("begin; set local search_path to pg_temp")
        .await
        .unwrap();
    client
}

async fn connect() -> Client {
    let url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL is set in mise.toml: run tests through `mise run test`");
    let (client, connection) = tokio_postgres::connect(&url, NoTls)
        .await
        .expect("cannot connect: start Postgres with `mise run db:up`");
    tokio::spawn(connection);
    client
}

async fn execute(client: &Client, statements: &[String]) {
    for statement in statements {
        if let Err(error) = client.batch_execute(statement).await {
            panic!("{error:?}\nin the statement\n{statement}");
        }
    }
}
