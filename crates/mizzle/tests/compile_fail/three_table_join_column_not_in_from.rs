// After two joins, a column of a table outside the three joined ones does not compile.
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
#[table(name = "pets")]
struct Pet {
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
        .left_join(cities, eq(cities.id, users.id))
        .inner_join(pets, eq(pets.id, users.id))
        .where_(eq(orders.id, 1));
}
