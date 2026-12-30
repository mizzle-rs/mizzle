// A column inside `sql!` must belong to a table in the query's FROM clause.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
}

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

fn main() {
    let _ = select(()).from(orders).where_(sql!("{} = 1", users.id));
}
