// drizzle-orm/type-tests/pg/insert.ts:510 and integration-tests/tests/pg/common-pt2.ts:2421
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "identity_columns")]
struct IdentityColumns {
    #[column(generated = sql!("1"))]
    generated_col: i32,
    #[column(generated_always_as_identity)]
    always_as_identity: i32,
    name: String,
}

fn main() {
    let _ = insert(identity_columns)
        .columns((identity_columns.name, identity_columns.always_as_identity))
        .values([("x", 2)]);
}
