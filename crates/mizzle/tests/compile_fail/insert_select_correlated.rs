// The query of an insert has no outer query whose columns it could use.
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
    let buyers = select((orders.user_id,))
        .from(orders)
        .correlated_with(users);
    let _ = insert(users).columns((users.id,)).select(buyers);
}
