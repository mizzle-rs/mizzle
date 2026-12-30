// A list of one field is a tuple too.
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
    let _ = select(users).from(users);
    let _ = select(cities.id).from(cities);
}
