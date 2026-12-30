use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
}

fn main() {
    let _ = insert(users)
        .values(&User { id: 1 })
        .on_conflict_do_nothing(DoNothing::target(orders.id));
}
