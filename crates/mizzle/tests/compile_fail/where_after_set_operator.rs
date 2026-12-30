// These clauses belong to one side. After the operator only `order_by`, `limit`,
// `offset` and further operators can follow.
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

fn main() {
    let both = || select(()).from(users).union(select(()).from(users));

    let _ = both().where_(eq(users.id, 1));
    let _ = both().group_by(users.id);
    let _ = both().having(eq(users.id, 1));
    let _ = both().distinct_on(users.id);
    let _ = both().for_(RowLock::update());
    let _ = both().correlated_with(orders);
    let _ = both().left_join(orders, eq(orders.user_id, users.id));
}
