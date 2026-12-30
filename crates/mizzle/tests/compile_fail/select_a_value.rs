// A bare value cannot be listed. `sql!(i32, "{}", 1)` can.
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
    let _ = select((users.id, 1)).from(users);
    let _ = select((cities.id, "a")).from(cities);
}
