// An alias is the table's name in the query, so it must differ from the
// other names too, also from a table with a schema.
use mizzle::prelude::*;

#[derive(Table)]
#[table(schema = "shop", name = "users")]
struct User {
    id: i32,
    manager_id: i32,
}

#[derive(Table)]
#[table(name = "cities")]
struct City {
    id: i32,
}

struct Users;

impl Alias for Users {
    const NAME: &'static str = "users";
}

fn main() {
    let manager = users.alias::<Users>();
    let _ = select(())
        .from(users)
        .inner_join(cities, eq(cities.id, users.id))
        .inner_join(manager, eq(manager.id, users.manager_id));
}
