// drizzle-orm/type-tests/pg/update.ts:276: an update has no joins before
// `from`.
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
    let _ = update(users).full_join(cities, eq(cities.id, 1));
}
