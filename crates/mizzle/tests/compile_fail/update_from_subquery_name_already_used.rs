// The subquery needs another name than the updated table.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    age: i32,
}

#[derive(Table)]
#[table(subquery, name = "users", ident = oldest)]
struct Oldest {
    id: i32,
}

fn main() {
    let ids = select((users.id,)).from(users).limit(10);
    let _ = update(users).from(ids.as_(oldest)).set(users.age, 30);
}
