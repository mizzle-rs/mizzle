// Without a column list, the query returns whole rows of the inserted table.
// drizzle-orm/type-tests/pg/insert.ts:277, :279
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users1")]
struct User1 {
    id: i32,
    name: String,
}

#[derive(Table)]
#[table(name = "users2")]
struct User2 {
    id: i32,
    first_name: String,
}

fn main() {
    let _ = insert(users1).select(select(()).from(users2));
}
