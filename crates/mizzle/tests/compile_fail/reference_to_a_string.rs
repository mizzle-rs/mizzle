use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    name: String,
}

fn main() {
    let name = "John".to_owned();
    let _ = select(()).from(users).where_(eq(users.name, &name));
    let _ = update(users).set(users.name, &name);
}
