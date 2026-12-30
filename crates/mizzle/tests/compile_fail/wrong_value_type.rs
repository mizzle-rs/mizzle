// Comparing a column with a value of another type does not compile.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
    total_cents: i64,
}

fn main() {
    let _ = select(())
        .from(orders)
        .where_(eq(orders.total_cents, "a lot"));
}
