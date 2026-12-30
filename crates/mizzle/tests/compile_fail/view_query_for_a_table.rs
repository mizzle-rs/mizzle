use mizzle::View;
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

#[derive(Table)]
#[table(name = "admins")]
struct Admin {
    id: i32,
}

fn main() {
    let _ = View::new(admins, select((users.id,)).from(users));
}
