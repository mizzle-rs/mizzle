// Postgres cannot see the updated table in the `on` of a join: "invalid
// reference to FROM-clause entry". The condition belongs in `where_`.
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

#[derive(Table)]
#[table(name = "states")]
struct State {
    id: i32,
}

fn main() {
    let _ = update(users)
        .from(cities)
        .left_join(states, eq(states.id, users.id));
}
