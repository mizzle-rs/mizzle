// A lateral subquery takes a name in the query, as any other joined table.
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
}

#[derive(Table)]
#[table(subquery, name = "users", ident = post_ids)]
struct PostId {
    id: i32,
}

fn main() {
    let ids = select((posts.id,)).from(posts);
    let _ = select(()).from(users).cross_join_lateral(ids.as_(post_ids));
}
