// Postgres does not know the names of selected columns in `where`, so a name
// given with `as_` cannot be compared.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

fn main() {
    let _ = select(())
        .from(users)
        .where_(eq(users.id.as_("user_id"), 1));
}
