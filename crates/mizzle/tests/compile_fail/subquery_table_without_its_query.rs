// `order_counts` is not in the database, so it needs the query that gives its
// rows.
use mizzle::prelude::*;

#[derive(Table)]
#[table(subquery, name = "order_counts")]
struct OrderCount {
    user_id: i32,
    count: i64,
}

fn main() {
    let _ = select(()).from(order_counts);
}
