// `in` needs a subquery with one column, and this one returns every column.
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
    let _ = select(())
        .from(orders)
        .where_(in_array(orders.user_id, select(()).from(users)));
}
