// `in_array` checks the list of its subquery. The error is about the table, not
// about a missing list of values.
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
    let _ = select(())
        .from(cities)
        .where_(in_array(cities.id, user_ids));
}
