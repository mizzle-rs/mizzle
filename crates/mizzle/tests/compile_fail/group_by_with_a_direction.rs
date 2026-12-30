// A group key has no direction, that belongs in `order_by`.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
    status: String,
}

fn main() {
    let _ = select((count(),)).from(orders).group_by(desc(orders.id));
}
