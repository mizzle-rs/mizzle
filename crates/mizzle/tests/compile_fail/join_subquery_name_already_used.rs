// A subquery needs a name of its own in the query, as a table does.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    user_id: i32,
}

#[derive(Table)]
#[table(subquery, name = "orders", ident = order_counts)]
struct OrderCount {
    user_id: i32,
    count: i64,
}

fn main() {
    let counts = select((orders.user_id, count()))
        .from(orders)
        .group_by(orders.user_id);
    let _ = select(()).from(orders).inner_join(
        counts.as_(order_counts),
        eq(order_counts.user_id, orders.user_id),
    );
}
