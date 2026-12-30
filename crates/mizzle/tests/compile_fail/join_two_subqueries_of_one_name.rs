// integration-tests/tests/pg/common-rqb.ts:1211: a query reads two different
// subqueries of one name.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "rqb_alias_users", ident = users)]
struct User {
    id: i32,
    name: Option<String>,
}

#[derive(Table)]
#[table(name = "rqb_alias_posts", ident = posts)]
struct Post {
    id: i32,
    author_id: Option<i32>,
}

#[derive(Table)]
#[table(subquery, name = "user_source", ident = first)]
struct First {
    id: i32,
    name: Option<String>,
}

#[derive(Table)]
#[table(subquery, name = "user_source", ident = second)]
struct Second {
    id: i32,
}

fn main() {
    let authors = select((users.id, users.name)).from(users).as_(first);
    let owners = select((users.id,)).from(users).as_(second);
    let _ = select((posts.id,))
        .from(posts)
        .left_join(authors, eq(first.id, posts.author_id))
        .left_join(owners, eq(second.id, posts.author_id));
}
