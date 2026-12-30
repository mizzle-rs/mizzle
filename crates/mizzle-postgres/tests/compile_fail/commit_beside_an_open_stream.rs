// The stream reads from the connection of the transaction until it is dropped.
use mizzle::prelude::*;
use mizzle_postgres::{Database, Error};

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

async fn read_one_and_commit(db: &Database) -> Result<(), Error> {
    let tx = db.begin().await?;
    let mut rows = tx.select(()).from(users).stream().await?;
    rows.try_next().await?;
    tx.commit().await?;
    Ok(())
}

fn main() {}
