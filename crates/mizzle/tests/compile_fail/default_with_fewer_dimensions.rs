// `type-tests/pg/array-defaults.ts:18`: an array with one dimension is not a
// default for a column with two.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "t")]
struct Row {
    #[column(default = vec![1, 2])]
    matrix: Vec<Vec<i32>>,
}

fn main() {}
