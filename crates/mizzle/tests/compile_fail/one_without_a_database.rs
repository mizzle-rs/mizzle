//! `select(..)` without a database only renders SQL, so it has no row to return.

use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

fn main() {
    let _ = select(()).from(users).one();
}
