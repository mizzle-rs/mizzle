// An index holds columns of its own table, also in an expression, a sort key and
// its condition.
use mizzle::prelude::*;
use mizzle::{Index, define};

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
}

fn main() {
    let _ = define(users).index(orders.id);
    let _ = define(users).index((users.name, orders.id));
    let _ = define(users).index(desc(orders.id));
    let _ = define(users).index(Index::on(users.id).where_(gt(orders.id, 1)));
}
