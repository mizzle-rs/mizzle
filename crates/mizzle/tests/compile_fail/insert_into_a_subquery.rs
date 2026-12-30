// A subquery has no rows to write.
use mizzle::prelude::*;

#[derive(Table)]
#[table(subquery, name = "order_counts")]
struct OrderCount {
    user_id: i32,
    count: i64,
}

fn main() {
    let _ = insert(order_counts);
}
