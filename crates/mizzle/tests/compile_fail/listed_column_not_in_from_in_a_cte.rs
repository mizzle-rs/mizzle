// A CTE checks the list of its query when `as_cte` names its rows.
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
    let _ = with([user_ids.as_cte(ids)]).select(()).from(cte(ids));
}
