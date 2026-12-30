// The table that a subquery is correlated with must be in the outer query.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    user_id: i32,
}

#[derive(Table)]
#[table(name = "cities")]
struct City {
    id: i32,
}

fn main() {
    let orders_of_user = select(())
        .from(orders)
        .correlated_with(users)
        .where_(eq(orders.user_id, users.id));
    let _ = select(()).from(cities).where_(exists(orders_of_user));
}
