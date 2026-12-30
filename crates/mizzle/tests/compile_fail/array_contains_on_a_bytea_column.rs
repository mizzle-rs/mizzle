// A `Vec<u8>` is `bytea`, not an array.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "files")]
struct File {
    id: i64,
    content: Vec<u8>,
}

fn main() {
    let _ = select(())
        .from(files)
        .where_(array_contains(files.content, [1_u8]));
}
