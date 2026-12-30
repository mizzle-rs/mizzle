// `like` on a column that Postgres does not store as text does not compile.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
    status: String,
}

fn main() {
    let _ = select(()).from(orders).where_(like(orders.id, "1%"));
}
