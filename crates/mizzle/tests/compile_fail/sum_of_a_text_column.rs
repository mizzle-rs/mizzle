// Postgres has no `sum(text)`, and Drizzle leaves that to the database.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
    status: String,
}

fn main() {
    let _ = select((sum(orders.status),)).from(orders);
}
