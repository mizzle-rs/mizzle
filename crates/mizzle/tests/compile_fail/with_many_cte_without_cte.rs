// The struct of a CTE describes its rows. `cte(newest)` reads them.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

#[derive(Table)]
#[table(subquery, name = "newest")]
struct NewestPost {
    user_id: i32,
}

fn main() {
    let _ = select(())
        .from(users)
        .with_many(newest, eq(newest.user_id, users.id));
}
