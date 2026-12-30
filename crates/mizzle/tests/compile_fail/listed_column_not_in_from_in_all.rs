// A query checks its list when it runs.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

#[derive(Table)]
#[table(name = "cities")]
struct City {
    id: i64,
}

async fn run<D: Session>(db: &D) {
    let _ = db.select((cities.id,)).from(users).all().await;
}

fn main() {}
