// A correlated subquery cannot run on its own, so it cannot be prepared either.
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
    let _: Prepared<(), _> = select(())
        .from(orders)
        .correlated_with(users)
        .where_(eq(orders.user_id, users.id))
        .prepare();
}
