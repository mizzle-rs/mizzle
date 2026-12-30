// A partial row's column takes a value of the column's type.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
}

fn main() {
    let _ = PartialRow::new(users).set(users.id, "John");
}
