// An array operator checks the list of the subquery on its right side.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

#[derive(Table)]
#[table(name = "cities")]
struct City {
    id: i64,
}

#[derive(Table)]
#[table(name = "posts")]
struct Post {
    tags: Vec<String>,
}

fn main() {
    let user_tags = select((posts.tags,)).from(users);
    let _ = select(())
        .from(posts)
        .where_(array_contains(posts.tags, user_tags));
}
