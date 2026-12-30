// drizzle-orm/type-tests/pg/insert.ts:295 and generated-columns.ts:100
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
    let _ = PartialRow::new(identity_columns).set(identity_columns.generated_col, 2);
}
