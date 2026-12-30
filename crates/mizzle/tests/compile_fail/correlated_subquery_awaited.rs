// A correlated subquery cannot run on its own: Postgres does not know the
// outer table there.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    user_id: i32,
}

async fn run<D: Session>(db: &D) {
    let _ = db
        .select(())
        .from(orders)
        .correlated_with(users)
        .where_(eq(orders.user_id, users.id))
        .all()
        .await;
}

fn main() {}
