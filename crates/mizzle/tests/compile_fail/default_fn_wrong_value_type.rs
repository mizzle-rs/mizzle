// `type-tests/pg/tables.ts:699` and `:701`: the function must return a value
// of the column's type.
use mizzle::prelude::*;

fn text() -> String {
    "1".to_owned()
}

#[derive(Table)]
#[table(name = "test")]
struct Test {
    #[column(default_fn = text)]
    id: i32,
}

fn main() {}
