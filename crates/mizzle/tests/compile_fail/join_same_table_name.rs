// Postgres cannot tell `"users"."id"` from `"shop"."users"."id"` when both
// tables are in the query, so one of them needs an alias.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

#[derive(Table)]
#[table(schema = "shop", name = "users", ident = shop_users)]
struct ShopUser {
    id: i32,
}

fn main() {
    let _ = select(())
        .from(users)
        .left_join(shop_users, eq(users.id, shop_users.id));
}
