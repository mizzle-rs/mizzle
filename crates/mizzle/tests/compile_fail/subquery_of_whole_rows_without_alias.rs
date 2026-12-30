// Whole rows of a table are named by an alias of it, not by the table.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

fn main() {
    let _ = select(()).from(select(()).from(users).as_(users));
}
