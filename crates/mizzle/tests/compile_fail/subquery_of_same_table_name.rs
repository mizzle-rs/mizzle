// Postgres reads `"users"."id"` in the subquery as the column of
// `"shop"."users"`, without an error.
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
    let _ = select(()).from(users).where_(exists(
        select(())
            .from(shop_users)
            .correlated_with(users)
            .where_(eq(shop_users.id, users.id)),
    ));
}
