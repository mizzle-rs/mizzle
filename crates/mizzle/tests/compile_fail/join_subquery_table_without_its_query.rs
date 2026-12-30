// As in `from`, a join needs the query of the subquery.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

#[derive(Table)]
#[table(subquery, name = "order_counts")]
struct OrderCount {
    user_id: i32,
    count: i64,
}

fn main() {
    let _ = select(())
        .from(users)
        .left_join(order_counts, eq(order_counts.user_id, users.id));
}
