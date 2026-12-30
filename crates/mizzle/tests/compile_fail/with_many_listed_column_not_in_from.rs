// The list is checked as soon as it is added. It lists only columns of its own
// tables.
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

fn main() {
    let _ = select(())
        .from(users)
        .with_many(select((users.id,)).from(posts), eq(posts.user_id, users.id));
}
