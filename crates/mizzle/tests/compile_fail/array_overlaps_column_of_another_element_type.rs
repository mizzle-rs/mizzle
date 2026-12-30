// Two array columns compare only when their elements have the same type.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "posts")]
struct Post {
    tags: Vec<String>,
    scores: Vec<i32>,
}

fn main() {
    let _ = select(())
        .from(posts)
        .where_(array_overlaps(posts.tags, posts.scores));
}
