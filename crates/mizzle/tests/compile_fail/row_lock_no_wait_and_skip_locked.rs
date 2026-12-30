// drizzle-orm/type-tests/pg/select.ts:916
// A lock cannot both fail on a locked row and skip it.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

fn main() {
    let _ = select(())
        .from(users)
        .for_(RowLock::share().of(users).no_wait().skip_locked());
}
