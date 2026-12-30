// `of` takes only a table of the query: Postgres rejects any other.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
}

fn main() {
    let _ = select(()).from(users).for_(RowLock::update().of(orders));
}
