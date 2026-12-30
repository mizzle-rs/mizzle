// The list is checked when the query is finished, but a condition where it
// stands, so the error points at its column.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
}

fn main() {
    let _ = select((users.id,)).from(users).where_(eq(orders.id, 1));
}
