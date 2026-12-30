// `type-tests/pg/array-defaults.ts:16`: a scalar is not a default for an array.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "t")]
struct Row {
    #[column(default = 1)]
    arr: Vec<i32>,
}

fn main() {}
