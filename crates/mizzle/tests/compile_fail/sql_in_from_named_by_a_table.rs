// The rows of a `sql!` do not come from the table, so they need another name.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

fn main() {
    let _ = select(()).from(sql!("(select * from {})", users).as_table(users));
}
