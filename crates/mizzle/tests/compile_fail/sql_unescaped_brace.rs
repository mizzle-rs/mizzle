// A brace that is not part of `{}` must be doubled, as in `format!`.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

fn main() {
    let _ = select(())
        .from(users)
        .where_(sql!("{} = any('{1,2}')", users.id));
}
