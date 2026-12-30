// drizzle-orm/type-tests/pg/insert.ts:331 and integration-tests/tests/pg/common-pt2.ts:2423
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    home_city: i32,
    current_city: Option<i32>,
    class: String,
}

fn main() {
    let _ = insert(users).columns((users.home_city, users.nope));
}
