// A typed `sql!` follows the comparison rules of its type.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
    name: String,
}

fn main() {
    let _ = select(())
        .from(users)
        .where_(eq(users.id, sql!(String, "upper({})", users.name)));
}
