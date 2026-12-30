//! Starts the service: brings the database up to date, then writes a note.
//! Run it with `mise run db:up` and `mise exec -- cargo run -p service-with-migrations`.
//! A second start finds nothing to migrate.
//!
//! It reads `DATABASE_URL`, which `mise.toml` sets for the test Postgres.

use migrations::MIGRATIONS;
use mizzle::prelude::*;
use mizzle_postgres::deadpool_postgres::{Manager, Pool};
use mizzle_postgres::tokio_postgres::NoTls;
use mizzle_postgres::{Database, MigrateOptions, migrate_with};
use service_with_migrations::notes;

// Not in the library, because the example that writes this file needs the library.
#[path = "../migrations/mod.rs"]
mod migrations;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = std::env::var("DATABASE_URL")?.parse()?;
    let db = Database::new(Pool::builder(Manager::new(config, NoTls)).build()?);

    // The list of the migrations that ran has a schema of its own, because other programs
    // use this database too. A service with its own database calls `migrate(&db, MIGRATIONS)`.
    let options = MigrateOptions::new().migrations_schema("notes_service_migrations");
    migrate_with(&db, MIGRATIONS, &options).await?;

    let new_note = PartialRow::new(notes).set(notes.text, "Buy milk");
    let note = db.insert(notes).values(&new_note).returning().one().await?;
    println!("Saved {note:?}");
    Ok(())
}
