// `count()` is an `i64`, so it does not compare with text.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
    status: String,
}

fn main() {
    let _ = select((count(),)).from(orders).having(gt(count(), "many"));
}
