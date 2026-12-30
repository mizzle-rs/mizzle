// `of "users"` cannot say which schema it means, and Postgres locks the rows
// of the first `users` in the query without an error.
use mizzle::prelude::*;

#[derive(Table)]
#[table(schema = "shop", name = "users", ident = shop_users)]
struct ShopUser {
    id: i32,
}

#[derive(Table)]
#[table(schema = "blog", name = "users", ident = blog_users)]
struct BlogUser {
    id: i32,
}

fn main() {
    let _ = select(())
        .from(shop_users)
        .inner_join(blog_users, eq(shop_users.id, blog_users.id))
        .for_(RowLock::update().of(blog_users));
}
