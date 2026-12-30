// A group in a column list with a column of a table outside the join does
// not compile.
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
    let _ = select((users.id, (cities.id, orders.id)))
        .from(users)
        .left_join(cities, eq(cities.id, users.id))
        .to_sql();
}
