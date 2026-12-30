// drizzle-orm/type-tests/pg/select.ts:1376, :1437, :1496, and with.ts:119, :121
// Only a subquery can use the tables before it, and Postgres rejects
// `lateral` before the name of a table or a CTE.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

#[derive(Table)]
#[table(name = "posts")]
struct Post {
    id: i32,
}

#[derive(Table)]
#[table(subquery, name = "post_ids")]
struct PostId {
    id: i32,
}

fn main() {
    let _ = select(())
        .from(users)
        .left_join_lateral(posts, sql!("true"));
    let _ = select(())
        .from(users)
        .inner_join_lateral(posts, sql!("true"));
    let _ = select(()).from(users).cross_join_lateral(posts);
    let _ = select(()).from(users).cross_join_lateral(cte(post_ids));
}
