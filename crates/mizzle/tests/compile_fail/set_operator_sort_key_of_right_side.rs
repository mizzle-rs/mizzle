// The result has the column names of the first side, so its columns sort it.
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
    let _ = select((users.id,))
        .from(users)
        .union(select((orders.user_id,)).from(orders))
        .order_by(orders.user_id);
}
