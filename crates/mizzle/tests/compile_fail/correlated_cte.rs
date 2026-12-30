// Postgres evaluates a CTE on its own, without the rows of the query after it.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    user_id: i32,
}

#[derive(Table)]
#[table(subquery, name = "buyers")]
struct Buyer {
    user_id: i32,
}

fn main() {
    let _ = select((orders.user_id,))
        .from(orders)
        .correlated_with(users)
        .where_(eq(orders.user_id, users.id))
        .as_cte(buyers);
}
