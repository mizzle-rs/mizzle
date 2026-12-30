// A view can only be read.
use mizzle::prelude::*;

#[derive(Table)]
#[table(view, name = "new_yorkers")]
struct NewYorker {
    id: i32,
}

fn main() {
    let _ = insert(new_yorkers);
    let _ = update(new_yorkers);
    let _ = delete(new_yorkers);
}
