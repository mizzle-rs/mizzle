// `count()` is an `i64`, and the struct has it first.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
    user_id: i32,
}

#[derive(Table)]
#[table(subquery, name = "order_counts")]
struct OrderCount {
    user_id: i32,
    count: i64,
}

fn main() {
    let counts = select((count(), orders.user_id))
        .from(orders)
        .group_by(orders.user_id);
    let _ = select(()).from(counts.as_(order_counts));
}
