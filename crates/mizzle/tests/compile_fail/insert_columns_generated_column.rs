// drizzle-orm/type-tests/pg/insert.ts:504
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
        .overriding_system_value()
        .columns((identity_columns.generated_col,));
}
