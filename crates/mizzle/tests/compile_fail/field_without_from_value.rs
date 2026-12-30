// Every field of a derived table must be readable from a database column.
use mizzle::prelude::*;

#[derive(Clone)]
struct OrderId(i64);

impl IntoValue for OrderId {
    fn into_value(self) -> Value {
        Value::I64(self.0)
    }
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: OrderId,
}

fn main() {}
