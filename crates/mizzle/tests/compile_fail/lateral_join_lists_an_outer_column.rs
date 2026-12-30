// An outer join can leave `customers` without a row, so its listed column is an
// `Option`, and the struct has a `String`.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "customers")]
struct Customer {
    id: i32,
    name: String,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i32,
    customer_id: i32,
}

#[derive(Table)]
#[table(subquery, name = "named_orders")]
struct NamedOrder {
    id: i32,
    name: String,
}

fn main() {
    let orders_of_customer = select((orders.id, customers.name))
        .from(orders)
        .correlated_with(customers)
        .where_(eq(orders.customer_id, customers.id));
    let _ = orders_of_customer.as_(named_orders);
}
