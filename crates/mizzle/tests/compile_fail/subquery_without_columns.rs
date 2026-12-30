// drizzle-orm/type-tests/pg/subquery.ts:210 to :226, and
// :228, :230, :232, :234, :236 for an update
// Drizzle refuses a subquery with an empty list in `from` and in each join.
// Here `()` means whole rows, which an empty struct does not describe.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

#[derive(Table)]
#[table(subquery, name = "empty_sq")]
struct Empty {}

fn main() {
    let empty = select(()).from(users);
    let _ = select(()).from(empty.as_(empty_sq));
}
