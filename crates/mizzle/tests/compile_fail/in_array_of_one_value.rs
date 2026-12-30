// `in_array` needs a list, also for one value.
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
    let _ = select(()).from(users).where_(in_array(users.id, 5));
    let _ = select(()).from(cities).where_(in_array(cities.id, "5"));
}
