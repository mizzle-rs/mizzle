// A subquery of a lateral join checks its list when `as_` names its rows. It
// names `users` as an outer table, but not `cities`.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

#[derive(Table)]
#[table(name = "cities")]
struct City {
    id: i64,
}

#[derive(Table)]
#[table(subquery, name = "ids")]
struct Id {
    id: i64,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    user_id: i64,
}

fn main() {
    let orders_of_user = select((cities.id,))
        .from(orders)
        .correlated_with(users)
        .where_(eq(orders.user_id, users.id));
    let _ = select(())
        .from(users)
        .cross_join_lateral(orders_of_user.as_(ids));
}
