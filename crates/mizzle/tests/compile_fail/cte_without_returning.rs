// A write without `returning` has no rows, so no query can read its CTE. `cte`
// refuses the name, so the kind of join makes no difference.
// drizzle-orm/type-tests/pg/with.ts:107 to :121, :123, :125, :189, :191, :290, :292
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "products")]
struct Product {
    id: i32,
}

#[derive(Table)]
#[table(name = "providers")]
struct Provider {
    id: i32,
}

struct Written;

impl Alias for Written {
    const NAME: &'static str = "written";
}

fn main() {
    let written = delete(products).as_cte(Written);
    let _ = with([written.clone()]).select(()).from(cte(Written));
    let _ = with([written.clone()])
        .select(())
        .from(providers)
        .left_join(cte(Written), sql!("true"));
    let _ = with([written])
        .update(products)
        .from(cte(Written))
        .set(products.id, 1);

    let _ = delete(products).as_cte(products.cte_alias::<Written>());
}
