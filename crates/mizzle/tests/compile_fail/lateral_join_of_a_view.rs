// drizzle-orm/type-tests/pg/select.ts:1380, :1441, :1500
// A view stands in FROM by its name, as a table does, and Postgres rejects
// `lateral` before a name.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

#[derive(Table)]
#[table(view, name = "new_yorkers")]
struct NewYorker {
    id: i32,
}

fn main() {
    let _ = select(())
        .from(users)
        .left_join_lateral(new_yorkers, sql!("true"));
    let _ = select(())
        .from(users)
        .inner_join_lateral(new_yorkers, sql!("true"));
    let _ = select(()).from(users).cross_join_lateral(new_yorkers);
}
