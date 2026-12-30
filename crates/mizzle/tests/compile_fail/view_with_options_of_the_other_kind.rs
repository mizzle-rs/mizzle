use mizzle::prelude::*;
use mizzle::{MaterializedView, StorageParameters, View, ViewOptions};

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

#[derive(Table)]
#[table(view, name = "same_users")]
struct SameUser {
    id: i32,
}

fn main() {
    let query = || select(()).from(users);
    let _ = View::new(same_users, query()).with(StorageParameters::default());
    let _ = View::new(same_users, query()).with_no_data();
    let _ = MaterializedView::new(same_users, query()).with(ViewOptions::default());
}
