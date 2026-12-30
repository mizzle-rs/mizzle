// An expression in a conflict target takes columns of the inserted table.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    status: String,
}

fn main() {
    let _ = insert(users)
        .values(&User { id: 1 })
        .on_conflict_do_nothing(DoNothing::target(sql!(String, "lower({})", orders.status)));
}
