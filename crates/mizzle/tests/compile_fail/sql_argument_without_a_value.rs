// A value in `sql!` needs a Postgres type, and Postgres has no unsigned `bigint`.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

fn main() {
    let _ = select(()).from(users).where_(sql!("{} = {}", users.id, 5_u64));
}
