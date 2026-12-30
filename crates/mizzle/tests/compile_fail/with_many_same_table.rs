// A list of the table itself needs an alias, as in `common_rqb.rs`. Without one
// the compiler cannot tell which of the two a column means.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "tasks")]
struct Task {
    id: i32,
    parent_id: Option<i32>,
}

fn main() {
    let _ = select(()).from(tasks).with_many(tasks, eq(tasks.parent_id, tasks.id));
}
