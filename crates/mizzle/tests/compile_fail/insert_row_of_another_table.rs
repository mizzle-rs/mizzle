// `values` takes rows of the table being inserted into.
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
    let order = Order { id: 1 };
    let _ = insert(users).values(&order);
}
