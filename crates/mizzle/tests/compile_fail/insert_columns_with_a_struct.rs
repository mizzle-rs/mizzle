// After a column list, a row is a tuple of the listed values, not the struct.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    home_city: i32,
    current_city: Option<i32>,
    class: String,
}

fn main() {
    let user = User {
        home_city: 1,
        current_city: None,
        class: "A".to_owned(),
    };
    let _ = insert(users).columns((users.class,)).values(&user);
}
