// A foreign key has the types of the columns that it references, and as many.
use mizzle::prelude::*;
use mizzle::{References, define};

#[derive(Clone, IntoValue, FromValue)]
struct OrderId(i64);

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: OrderId,
    version: i32,
}

#[derive(Table)]
#[table(name = "lines")]
struct Line {
    order_id: OrderId,
    product_id: i64,
}

fn main() {
    let _ = define(lines).foreign_key(lines.product_id, orders.id);
    let _ = define(lines).foreign_key(lines.product_id, References::to(orders.id));
    let _ = define(lines).foreign_key(
        (lines.order_id, lines.product_id),
        (orders.id, orders.version),
    );
    let _ = define(lines).foreign_key(lines.order_id, (orders.id, orders.version));
    let two_columns = References::to((orders.id, orders.version));
    let _ = define(lines).foreign_key(lines.order_id, two_columns);
}
