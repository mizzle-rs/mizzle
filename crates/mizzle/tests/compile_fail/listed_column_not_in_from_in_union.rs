// A set operator checks the lists of both sides.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

#[derive(Table)]
#[table(name = "cities")]
struct City {
    id: i64,
}

fn main() {
    let bad = || select((cities.id,)).from(users);
    let good = || select((users.id,)).from(users);
    let _ = bad().union(good());
    let _ = good().union(bad());
}
