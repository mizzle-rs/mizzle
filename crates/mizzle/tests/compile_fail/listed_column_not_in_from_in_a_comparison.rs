// A comparison checks the list of the subquery on its right side.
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

fn main() {
    let user_ids = select((cities.id,)).from(users);
    let _ = select(()).from(cities).where_(eq(cities.id, user_ids));
}
