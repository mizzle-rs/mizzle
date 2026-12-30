// The left side of a comparison is a column or an expression, not a value.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
    status: String,
}

fn main() {
    let _ = select(()).from(orders).where_(eq(1, orders.id));
}
