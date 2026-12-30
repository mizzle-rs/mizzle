// Postgres computes a generated column only from columns of the same row.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "cities")]
struct City {
    name: String,
}

#[derive(Table)]
#[table(name = "users")]
struct User {
    name: String,
    #[column(generated = sql!("lower({})", cities.name))]
    key: String,
}

fn main() {}
