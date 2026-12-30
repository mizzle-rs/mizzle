// The list holds the element type of the column.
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
        .where_(array_contains(posts.tags, [1, 2]));
}
