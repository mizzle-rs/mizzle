//! The Postgres side of the tests with random schemas.

#![expect(clippy::panic, reason = "test helpers fail the test loudly")]

use tokio_postgres::{Client, Config, NoTls};

pub async fn run(seed: u64, client: &Client, statements: &[String]) {
    let sql = statements.join("\n");
    if let Err(error) = client.batch_execute(&sql).await {
        panic!("seed {seed}: {error:?}\nin the statements\n{sql}");
    }
}

/// Fails when two databases differ. Both are from [`catalog`].
pub fn assert_same(seed: u64, actual: &[String], expected: &[String], sql: &str) {
    let only_in = |left: &[String], right: &[String]| -> Vec<String> {
        let is_missing = |line: &&String| !right.contains(line);
        left.iter().filter(is_missing).cloned().collect()
    };
    let (extra, missing) = (only_in(actual, expected), only_in(expected, actual));
    assert!(
        extra.is_empty() && missing.is_empty(),
        "seed {seed}: after\n{sql}\nthe database has\n{extra:#?}\ninstead of\n{missing:#?}"
    );
}

/// One line for everything that the database has.
pub async fn catalog(client: &Client) -> Vec<String> {
    let query = include_str!("catalog.sql");
    let rows = client.query(query, &[]).await.unwrap();
    rows.iter().map(|row| without_order(row.get(0))).collect()
}

/// An added column is the last one of its table, also in the `*` of a view, so the words of a
/// view are sorted.
fn without_order(line: String) -> String {
    if !line.starts_with("view ") {
        return line;
    }
    let mut words: Vec<&str> = line.split([' ', ',', '\n', ';']).collect();
    words.sort_unstable();
    words.join(" ")
}

/// A connection to a new database.
pub async fn create_database(name: &str) -> Client {
    let url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL is set in mise.toml: run tests through `mise run test`");
    let mut config: Config = url.parse().unwrap();
    let client = connect(&config).await;
    // Two calls, because `create database` cannot share a message with another statement.
    for sql in [
        format!("drop database if exists {name} with (force)"),
        format!("create database {name}"),
    ] {
        client.batch_execute(&sql).await.unwrap();
    }
    connect(config.dbname(name)).await
}

async fn connect(config: &Config) -> Client {
    let (client, connection) = config
        .connect(NoTls)
        .await
        .expect("cannot connect: start Postgres with `mise run db:up`");
    tokio::spawn(connection);
    client
}
