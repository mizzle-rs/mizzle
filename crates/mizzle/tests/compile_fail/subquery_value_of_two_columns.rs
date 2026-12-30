// drizzle-orm/type-tests/pg/subquery.ts:126
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
}

#[derive(Table)]
#[table(name = "posts")]
struct Post {
    author_id: i32,
}

fn main() {
    let author = select((users.name, users.id))
        .from(users)
        .correlated_with(posts)
        .where_(eq(users.id, posts.author_id));
    let _ = select((author.as_value(),)).from(posts);
}
