use mizzle::View;
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: Option<String>,
}

#[derive(Table)]
#[table(view, name = "names")]
struct Name {
    id: i32,
    name: String,
}

fn main() {
    let query = select((users.id, users.name)).from(users);
    let _ = View::new(names, query);
}
