// The query lists one column for each column of the insert.
// drizzle-orm/type-tests/pg/insert.ts:392, :399, :406
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users1")]
struct User1 {
    name: String,
    admin: bool,
}

#[derive(Table)]
#[table(name = "users2")]
struct User2 {
    first_name: String,
    admin: bool,
}

fn main() {
    let query = select((users2.first_name, users2.admin)).from(users2);
    let _ = insert(users1).columns((users1.name,)).select(query);
}
