// Nothing gives a sort key's type, so its `sql!` must name one.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
}

fn main() {
    let _ = select(()).from(orders).order_by(sql!("abs({})", orders.id));
}
