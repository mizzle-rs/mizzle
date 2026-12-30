// One level deep: the list cannot have lists.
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
    let posts_with_blogs = select(()).from(posts).with_many(blogs, eq(blogs.id, posts.id));
    let _ = select(())
        .from(users)
        .with_many(posts_with_blogs, eq(posts.user_id, users.id));
}
