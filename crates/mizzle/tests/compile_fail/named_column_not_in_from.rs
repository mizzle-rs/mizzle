// Naming a column does not hide that its table is not in FROM.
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
        .order_by(desc(users.id.as_("user_id")));
}
