// An insert checks the list of its query.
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
    let _ = insert(cities).columns((cities.id,)).select(user_ids);
}
