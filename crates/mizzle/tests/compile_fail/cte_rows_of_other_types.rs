// Whole rows of a table do not fit a struct that names one column.
// drizzle-orm/type-tests/pg/with.ts:347, :349
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "providers")]
struct Provider {
    id: i32,
    provider_name: String,
}

#[derive(Table)]
#[table(subquery, name = "providers_sq")]
struct ProviderName {
    name: String,
}

fn main() {
    let _ = select(()).from(providers).as_cte(providers_sq);
}
