// A check reads only the row that it checks.
use mizzle::define;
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
    let _ = define(users).check("users_check", gt(orders.id, 0));
}
