//! The smallest program with mizzle: connect a pool, then write and read rows
//! in a transaction. Run it with `mise run db:up` and `mise exec -- cargo run -p basic`.
//!
//! It reads `DATABASE_URL`, which `mise.toml` sets for the test Postgres.

use std::time::Duration;

use mizzle::prelude::*;
use mizzle_postgres::Database;
use mizzle_postgres::deadpool_postgres::{Manager, Pool, Runtime};
use mizzle_postgres::tokio_postgres::{Config, NoTls};

#[derive(Debug, Table)]
#[table(name = "users")]
struct User {
    id: i64,
    name: String,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut config: Config = std::env::var("DATABASE_URL")?.parse()?;
    config.options(concat!(
        // Postgres stops a dropped query within a second (Postgres 14 or later).
        "-c client_connection_check_interval=1s ",
        // Postgres stops a statement that runs longer than this.
        "-c statement_timeout=30s",
    ));

    let pool = Pool::builder(Manager::new(config, NoTls))
        .max_size(16)
        // Without a timeout, a query waits for a free connection forever.
        .wait_timeout(Some(Duration::from_secs(5)))
        // Without one, a server that accepts the connection and then says nothing stops a
        // query forever.
        .create_timeout(Some(Duration::from_secs(5)))
        .runtime(Runtime::Tokio1)
        .build()?;
    let db = Database::new(pool);

    let tx = db.begin().await?;
    tx.execute(sql!(
        "create temporary table users (id bigint primary key, name text not null)"
    ))
    .await?;
    let new_users = [(4, "Ada"), (5, "Grace"), (6, "Edsger")].map(|(id, name)| User {
        id,
        name: name.to_owned(),
    });
    tx.insert(users).values(&new_users).await?;

    let found = tx
        .select(())
        .from(users)
        .where_(gte(users.id, 5))
        .order_by(users.id)
        .all()
        .await?;
    println!("Users with id >= 5: {found:?}");

    // Undoes everything, so the example leaves nothing in the database. To save
    // the writes, call `tx.commit()`.
    tx.rollback().await?;
    Ok(())
}
