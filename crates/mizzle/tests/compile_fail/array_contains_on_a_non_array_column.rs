// `array_contains` on a column that is not an array does not compile.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "posts")]
struct Post {
    id: i64,
    title: String,
}

fn main() {
    let _ = select(())
        .from(posts)
        .where_(array_contains(posts.title, ["a"]));
}
