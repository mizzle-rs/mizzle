// A join of an update cannot repeat the updated table either.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    city_id: i32,
}

#[derive(Table)]
#[table(name = "cities")]
struct City {
    id: i32,
    state_id: Option<i32>,
}

fn main() {
    let _ = update(users)
        .from(cities)
        .left_join(users, eq(cities.id, 1))
        .set(users.id, 1);
}
