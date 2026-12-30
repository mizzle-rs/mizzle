// The column of the subquery must hold the type of the left side.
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
    let names = select((users.name,)).from(users);
    let _ = select(())
        .from(orders)
        .where_(in_array(orders.user_id, names));
}
