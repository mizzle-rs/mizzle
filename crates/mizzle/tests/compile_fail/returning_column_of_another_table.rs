// `returning_columns` only takes columns of the table inserted into.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i32,
}

fn main() {
    let _ = insert(users)
        .values(&User { id: 1 })
        .returning_columns((users.id, orders.id));
}
