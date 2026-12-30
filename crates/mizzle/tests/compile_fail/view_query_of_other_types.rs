use mizzle::View;
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
}

#[derive(Table)]
#[table(view, name = "names")]
struct Name {
    id: i32,
    name: String,
}

fn main() {
    let query = select((users.name, users.id)).from(users);
    let _ = View::new(names, query);
}
