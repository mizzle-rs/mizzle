// A column of a table not in FROM cannot be sorted with `desc`.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
}

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

fn main() {
    let _ = select(()).from(orders).order_by(desc(users.id));
}
