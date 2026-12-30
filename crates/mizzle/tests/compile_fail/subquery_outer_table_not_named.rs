// A subquery that uses a column of the outer query must name its table with
// `correlated_with`.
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

fn main() {
    let orders_of_user = select(()).from(orders).where_(eq(orders.user_id, users.id));
    let _ = select(()).from(users).where_(exists(orders_of_user));
}
