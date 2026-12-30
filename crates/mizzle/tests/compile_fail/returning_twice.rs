// drizzle-orm/type-tests/pg/delete.ts:76, insert.ts:207 and update.ts:80
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
}

fn main() {
    let row = PartialRow::new(users).set(users.name, "a");
    let _ = insert(users).values(&row).returning().returning();
    let _ = update(users).set(users.name, "a").returning().returning();
    let _ = delete(users).returning().returning();
}
