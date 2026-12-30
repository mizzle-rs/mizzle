// The sides of a set operator return the same types in the same order.
// drizzle-orm/type-tests/pg/set-operators.ts:209 to :278
// integration-tests/tests/pg/common-pt2.ts:93 and :164
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "cities")]
struct City {
    id: i32,
    name: String,
    population: Option<i32>,
}

fn main() {
    let id = || select((cities.id,)).from(cities);
    let id_and_name = || select((cities.id, cities.name)).from(cities);

    let _ = select(()).from(cities).union(id());
    let _ = id().union(select(()).from(cities));
    let _ = id().intersect(select(()).from(cities).intersect(select(()).from(cities)));
    let _ = id().union(id()).union(id_and_name());
    let _ = id_and_name().except(select((cities.name, cities.id)).from(cities));
    let _ = id().union_all(select((cities.population,)).from(cities));
}
