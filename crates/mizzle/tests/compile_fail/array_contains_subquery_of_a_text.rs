// The subquery must list an array. The error names the type of its column.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "posts")]
struct Post {
    title: String,
    tags: Vec<String>,
}

fn main() {
    let titles = select((posts.title,)).from(posts);
    let _ = select(())
        .from(posts)
        .where_(array_contains(posts.tags, titles));
}
