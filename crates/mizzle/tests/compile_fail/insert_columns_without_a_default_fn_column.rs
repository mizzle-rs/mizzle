// An insert that lists its columns calls no `default_fn` and no `on_update_fn`, so
// they do not fill a column that is left out.
use mizzle::prelude::*;

fn new_id() -> i32 {
    7
}

#[derive(Table)]
#[table(name = "documents")]
struct Document {
    #[column(default_fn = new_id)]
    id: i32,
    title: String,
}

#[derive(Table)]
#[table(name = "visits")]
struct Visit {
    #[column(on_update_fn = new_id)]
    version: i32,
    page: String,
}

fn main() {
    let _ = insert(documents).columns((documents.title,));
    let _ = insert(visits).columns((visits.page,));
}
