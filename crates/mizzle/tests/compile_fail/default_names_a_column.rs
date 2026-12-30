// Postgres refuses a default that reads another column of the row.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    name: String,
    #[column(default = sql!("lower({})", users.name))]
    key: String,
}

fn main() {}
