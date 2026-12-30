// `from(orders.alias::<Recent>())` would read every order, not the CTE, so an
// alias of a table cannot name one.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i32,
}

struct Recent;

impl Alias for Recent {
    const NAME: &'static str = "recent";
}

fn main() {
    let recent = orders.alias::<Recent>();
    let _ = select(()).from(orders).limit(10).as_cte(recent);
    let _ = select(()).from(cte(orders));
}
