// drizzle-orm/type-tests/pg/generated-columns.ts:109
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
    let _ = update(identity_columns)
        .set(identity_columns.name, "test")
        .set(identity_columns.generated_col, 2);
}
