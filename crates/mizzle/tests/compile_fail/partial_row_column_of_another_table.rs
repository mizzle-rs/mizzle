// A partial row only takes columns of its own table.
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
    let _ = PartialRow::new(users).set(orders.id, 1);
}
