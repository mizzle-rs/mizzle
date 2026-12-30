// A key of `distinct on` has no direction, that belongs in `order_by`.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
    status: String,
}

fn main() {
    let _ = select(()).from(orders).distinct_on(desc(orders.id));
}
