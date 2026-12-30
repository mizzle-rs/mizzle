//! Starts the service: brings the database up to date, then wires the use cases.
//!
//! `tests/migrations.rs` runs it on a database of its own. Started by hand under
//! mise, it creates its tables in the database that the tests of the other crates
//! share, because `mise.toml` sets `DATABASE_URL`.

use migrations::MIGRATIONS;
use mizzle_postgres::deadpool_postgres::{Manager, Pool};
use mizzle_postgres::tokio_postgres::NoTls;
use mizzle_postgres::{Database, migrate};
use rct_orders::app::OrderService;
use rct_orders_service::postgres::PgUnitOfWork;

// Not in the library, because the example that writes this file needs the library.
#[path = "../migrations/mod.rs"]
mod migrations;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = std::env::var("DATABASE_URL")?.parse()?;
    let db = Database::new(Pool::builder(Manager::new(config, NoTls)).build()?);

    migrate(&db, MIGRATIONS).await?;

    let _orders = OrderService::new(Box::new(PgUnitOfWork::new(db)));
    // rct starts its HTTP server here, with the use cases.
    println!("the orders service is ready");
    Ok(())
}
