// The first columns of a foreign key are of the table that it belongs to, and the
// second ones of one table of the database.
use mizzle::define;
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
}

#[derive(Table)]
#[table(name = "lines")]
struct Line {
    order_id: i64,
    number: i64,
}

#[derive(Table)]
#[table(view, name = "open_orders")]
struct OpenOrder {
    id: i64,
}

fn main() {
    let _ = define(lines).foreign_key(orders.id, lines.order_id);
    let _ = define(lines).foreign_key((lines.order_id, lines.number), (orders.id, lines.number));
    let _ = define(lines).foreign_key(lines.order_id, open_orders.id);
}
