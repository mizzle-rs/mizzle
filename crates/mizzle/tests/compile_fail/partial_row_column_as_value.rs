// An inserted row cannot read a column, as in Drizzle. Only an update can.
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
    let _ = PartialRow::new(users).set(users.id, users.city_id);
}
