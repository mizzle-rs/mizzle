// integration-tests/tests/pg/common-rqb.ts:1126: both columns of a relation must be
// of its two tables.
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
    user_id: i32,
}

#[derive(Table)]
#[table(name = "blogs")]
struct Blog {
    id: i32,
}

fn main() {
    let _ = select(()).from(users).with_many(posts, eq(blogs.id, users.id));
    let _ = select(()).from(users).with_many(posts, eq(posts.user_id, blogs.id));
}
