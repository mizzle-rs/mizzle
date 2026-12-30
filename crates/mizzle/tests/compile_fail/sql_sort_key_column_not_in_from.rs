// A column inside a `sql!` sort key must belong to a table in FROM.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
}

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

fn main() {
    let _ = select(())
        .from(orders)
        .order_by(desc(sql!(i64, "abs({})", users.id)));
}
