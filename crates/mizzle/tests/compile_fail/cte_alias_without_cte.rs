// The alias names a CTE. Without `cte(..)`, `from` would read every row of the
// table under that alias.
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
    let recent = orders.cte_alias::<Recent>();
    let newest = select(()).from(orders).limit(10).as_cte(recent);
    let _ = with([newest]).select(()).from(recent);
    let _ = delete(recent);
}
