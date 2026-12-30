// A group in a column list holds columns and expressions, no further group.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

fn main() {
    let _ = select((users.id, (users.id, (users.id,))))
        .from(users)
        .to_sql();
}
