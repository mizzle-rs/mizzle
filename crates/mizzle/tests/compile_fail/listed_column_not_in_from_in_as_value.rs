// `as_value` checks the list of its subquery.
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
    let _ = select((user_ids.as_value(),)).from(cities).to_sql();
}
