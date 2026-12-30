// A column of an alias is not in scope when only the aliased table is in FROM.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

struct Customer;

impl Alias for Customer {
    const NAME: &'static str = "customer";
}

fn main() {
    let customer = users.alias::<Customer>();
    let _ = select(()).from(users).where_(eq(customer.id, 1));
}
