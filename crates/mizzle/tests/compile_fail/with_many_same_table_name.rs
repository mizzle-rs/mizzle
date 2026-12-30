// Postgres reads `"users"."id"` in the list as the column of `"shop"."users"`,
// without an error.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

#[derive(Table)]
#[table(name = "cities")]
struct City {
    id: i32,
}

#[derive(Table)]
#[table(schema = "shop", name = "users", ident = shop_users)]
struct ShopUser {
    id: i32,
}

fn main() {
    let _ = select(())
        .from(cities)
        .left_join(users, eq(users.id, cities.id))
        .with_many(shop_users, eq(shop_users.id, users.id));
}
