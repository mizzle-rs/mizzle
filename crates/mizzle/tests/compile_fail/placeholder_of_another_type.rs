// A placeholder goes only where a value of its type goes.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
    name: String,
}

#[derive(Placeholders)]
struct Input {
    id: i32,
    ids: Vec<i32>,
}

fn main() {
    let input = Input::placeholders();
    let _ = select(()).from(users).where_(eq(users.id, input.id));
    let _ = select(()).from(users).where_(in_array(users.id, input.ids));
    let _ = select(()).from(users).limit(input.id);
    let _ = update(users).set(users.name, input.id);
}
