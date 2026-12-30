// `type-tests/pg/array-defaults.ts:20`: the elements have the type of the
// column.
use mizzle::prelude::*;

#[derive(Clone, IntoValue, FromValue)]
enum Letter {
    A,
    B,
}

#[derive(Table)]
#[table(name = "t")]
struct Row {
    #[column(default = vec!["c"])]
    branded: Vec<Letter>,
}

fn main() {}
