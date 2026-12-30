// As in a select, `from` needs the query of the subquery.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    orders: i64,
}

#[derive(Table)]
#[table(subquery, name = "order_counts")]
struct OrderCount {
    user_id: i32,
    count: i64,
}

fn main() {
    let _ = update(users)
        .from(order_counts)
        .set(users.orders, order_counts.count);
}
