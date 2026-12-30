// drizzle-orm/type-tests/pg/insert.ts:319
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    home_city: i32,
    current_city: Option<i32>,
    class: String,
}

fn main() {
    let _ = insert(users)
        .columns((users.home_city, users.class))
        .values([(1, "A", 2)]);
}
