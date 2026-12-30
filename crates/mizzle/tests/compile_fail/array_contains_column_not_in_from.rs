// The array on the right side is of a table that is not in the query.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "posts")]
struct Post {
    tags: Vec<String>,
}

#[derive(Table)]
#[table(name = "users")]
struct User {
    interests: Vec<String>,
}

fn main() {
    let _ = select(())
        .from(posts)
        .where_(array_contains(posts.tags, users.interests));
}
