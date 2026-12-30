// A unique constraint holds columns of its own table, and no expression.
use mizzle::define;
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
}

fn main() {
    let _ = define(users).unique((users.name, orders.id));
    let _ = define(users).unique(sql!(String, "lower({})", users.name));
}
