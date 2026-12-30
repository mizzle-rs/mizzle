// `concat` joins texts, so a number needs a cast in `sql!`.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

fn main() {
    let _ = select((concat(users.id, "!"),)).from(users);
}
