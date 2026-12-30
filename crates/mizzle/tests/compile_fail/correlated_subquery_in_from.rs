// Postgres evaluates a subquery in FROM on its own, before the join, unless the
// join is lateral.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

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
    let counts = select((orders.user_id, count()))
        .from(orders)
        .correlated_with(users)
        .where_(eq(orders.user_id, users.id));
    let _ = select(())
        .from(users)
        .left_join(counts.as_(order_counts), eq(order_counts.user_id, users.id));
}
