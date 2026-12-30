// Both sides of a correlated subquery name the outer table.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    user_id: i32,
}

fn main() {
    let ids = || select((orders.user_id,)).from(orders);
    let own_ids = ids()
        .correlated_with(users)
        .where_(eq(orders.user_id, users.id));
    let _ = select(()).from(users).where_(exists(own_ids.union(ids())));
}
