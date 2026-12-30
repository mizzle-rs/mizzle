// The condition of `with_many` is where the list uses the tables of the query.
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
    let of_user = select(())
        .from(posts)
        .correlated_with(users)
        .where_(eq(posts.user_id, users.id));
    let _ = select(()).from(users).with_many(of_user, sql!("true"));
}
