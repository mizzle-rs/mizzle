// A column inside a `sql!` written to a column must belong to the updated
// table.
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
    let _ = update(users).set(users.id, sql!("{} + 1", orders.id));
}
