// A runtime string never becomes SQL text: the template must be a literal.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

fn main() {
    let template = format!("{} = 1", "id");
    let _ = select(()).from(users).where_(sql!(template));
}
