// Every field of a `Placeholders` struct must become a query parameter.
use mizzle::prelude::*;

struct UserId(i64);

#[derive(Placeholders)]
struct ById {
    id: UserId,
}

fn main() {}
