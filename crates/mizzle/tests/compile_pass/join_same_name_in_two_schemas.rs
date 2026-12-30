// Postgres tells `"shop"."users"."id"` and `"crm"."users"."id"` apart, so
// neither table needs an alias.
use mizzle::prelude::*;

#[derive(Table)]
#[table(schema = "shop", name = "users", ident = shop_users)]
#[expect(dead_code, reason = "rows are never built")]
struct ShopUser {
    id: i32,
}

#[derive(Table)]
#[table(schema = "crm", name = "users", ident = crm_users)]
#[expect(dead_code, reason = "rows are never built")]
struct CrmUser {
    id: i32,
}

fn main() {
    let (sql, _) = select(())
        .from(shop_users)
        .left_join(crm_users, eq(shop_users.id, crm_users.id))
        .to_sql();
    assert_eq!(
        sql,
        r#"select "shop"."users"."id", "crm"."users"."id" from "shop"."users" left join "crm"."users" on "shop"."users"."id" = "crm"."users"."id""#
    );
}
