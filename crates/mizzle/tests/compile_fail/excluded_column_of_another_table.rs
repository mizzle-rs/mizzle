// `excluded(..)` in `DoUpdate::set` takes a column of the inserted table.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i32,
}

fn main() {
    let _ = DoUpdate::target(users.id).set(users.id, excluded(orders.id));
}
