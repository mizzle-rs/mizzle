// The function of a nullable column returns an `Option`, as `set` takes one.
use mizzle::prelude::*;

fn editor() -> String {
    "system".to_owned()
}

#[derive(Table)]
#[table(name = "documents")]
struct Document {
    #[column(on_update_fn = editor)]
    edited_by: Option<String>,
}

fn main() {}
