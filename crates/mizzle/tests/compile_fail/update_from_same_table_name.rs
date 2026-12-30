// Postgres rejects `update "users" .. from "users"`: one of the two needs an
// alias.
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
    let _ = update(users).from(users).set(users.id, 1);
}
