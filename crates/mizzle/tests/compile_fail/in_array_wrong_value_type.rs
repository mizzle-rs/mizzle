// An `in_array` list of values of another type does not compile.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
    status: String,
}

fn main() {
    let _ = select(())
        .from(orders)
        .where_(in_array(orders.id, ["placed", "paid"]));
}
