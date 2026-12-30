// A join's `on` condition with a column of a table outside the join does not compile.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

#[derive(Table)]
#[table(name = "cities")]
struct City {
    id: i64,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
}

fn main() {
    let _ = select(())
        .from(users)
        .left_join(cities, eq(orders.id, users.id));
}
