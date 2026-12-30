// One element is not a list.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "posts")]
struct Post {
    id: i64,
    tags: Vec<String>,
}

fn main() {
    let _ = select(())
        .from(posts)
        .where_(array_contains(posts.tags, "a"));
}
