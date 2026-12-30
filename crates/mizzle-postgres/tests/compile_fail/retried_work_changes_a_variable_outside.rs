use mizzle::prelude::*;
use mizzle_postgres::{Database, Error, TransactionOptions};

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

// `work` can run more than once, and the ids of a failed run would stay.
async fn copy_ids(db: &Database) -> Result<Vec<i32>, Error> {
    let mut ids = Vec::new();
    let options = TransactionOptions::serializable();
    db.transaction_with_retries(options, 3, async |tx| {
        for user in tx.select(()).from(users).all().await? {
            ids.push(user.id);
        }
        Ok::<_, Error>(())
    })
    .await?;
    Ok(ids)
}

fn main() {}
