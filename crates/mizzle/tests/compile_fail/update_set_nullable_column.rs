// A column that can be `NULL` cannot be written to one that cannot.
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
        .set(users.city_id, cities.state_id);
}
