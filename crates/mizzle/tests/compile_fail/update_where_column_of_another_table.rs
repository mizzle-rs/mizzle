// An update's condition uses only columns of the updated table.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
    total_cents: i64,
}

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

fn main() {
    let _ = update(orders)
        .set(orders.total_cents, 0)
        .where_(eq(users.id, 1));
}
