// A subquery in `from` checks its list when `as_` names its rows.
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

#[derive(Table)]
#[table(subquery, name = "ids")]
struct Id {
    id: i64,
}

fn main() {
    let user_ids = select((cities.id,)).from(users);
    let _ = select(()).from(user_ids.as_(ids));
}
