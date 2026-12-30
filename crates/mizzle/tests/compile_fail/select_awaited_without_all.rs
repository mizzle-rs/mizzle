// A select runs with `all`, `one` or `optional`, and is not a future itself.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

async fn run<D: Session>(db: &D) {
    let _ = db.select(()).from(users).await;
    let _ = db.select((users.id,)).from(users).await;
}

fn main() {}
