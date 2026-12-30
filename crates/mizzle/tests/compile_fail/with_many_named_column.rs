// A record has no names, so `order by "id"` would sort by the column `id` of the
// table, without an error.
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

fn main() {
    let newest_first = sql!(i32, "-{}", posts.id).as_("id");
    let _ = select(()).from(users).with_many(
        select((newest_first.clone(),)).from(posts).order_by(newest_first),
        eq(posts.user_id, users.id),
    );
}
