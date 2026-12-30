use mizzle::prelude::*;
use mizzle::{MaterializedView, View};

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

#[derive(Table)]
#[table(view, name = "same_users")]
struct SameUser {
    id: i32,
}

// drizzle-orm/type-tests/pg/alias.ts:219 and :221
fn main() {
    let query = || select(()).from(users);
    let _: View = MaterializedView::new(same_users, query());
    let _: MaterializedView = View::new(same_users, query());
}
