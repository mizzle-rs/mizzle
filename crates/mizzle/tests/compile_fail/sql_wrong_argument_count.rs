// The number of `{}` in a `sql!` template must match its arguments.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

fn main() {
    let _ = select(()).from(users).where_(sql!("{} = {}", users.id));
}
