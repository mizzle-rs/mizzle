// A plain value is not a sort key: `order by $1 desc` would sort by nothing.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
}

fn main() {
    let _ = select(()).from(orders).order_by(desc("id"));
}
