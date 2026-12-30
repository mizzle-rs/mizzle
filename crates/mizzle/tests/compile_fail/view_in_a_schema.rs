// A schema lists tables. A view has no columns to create.
use mizzle::prelude::*;
use mizzle::{Schema, define};

#[derive(Table)]
#[table(view, name = "new_yorkers")]
struct NewYorker {
    id: i32,
}

fn main() {
    let _ = Schema::new().table(new_yorkers);
    let _ = define(new_yorkers);
}
