// A generated column takes an expression of its own type.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    name: Option<String>,
    #[column(generated = is_null(users.name))]
    is_named: String,
}

fn main() {}
