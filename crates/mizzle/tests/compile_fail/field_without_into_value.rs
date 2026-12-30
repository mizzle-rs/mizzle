// Every field of a derived table must become a query parameter, so the
// struct can be inserted.
use mizzle::prelude::*;

#[derive(Clone)]
struct OrderId(i64);

impl FromValue for OrderId {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        i64::from_value(value).map(OrderId)
    }
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: OrderId,
}

fn main() {}
