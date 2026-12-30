// The keys of Drizzle's `$inferInsert` that are not optional
// (`tests/insert_models.rs` has the inserts that compile).
use mizzle::prelude::*;

// drizzle-orm/type-tests/pg/tables.ts:134
#[derive(Table)]
#[table(name = "cities_table", ident = cities)]
struct City {
    #[column(sql_type = "smallserial", primary_key)]
    id: i16,
    name: String,
    #[column(default = Some(0))]
    population: Option<i32>,
}

// drizzle-orm/type-tests/pg/tables.ts:148
#[derive(Table)]
#[table(name = "classes_table", ident = classes)]
struct Class {
    #[column(sql_type = "serial", primary_key)]
    id: i32,
    class: Option<String>,
    sub_class: String,
}

// drizzle-orm/type-tests/pg/tables.ts:934
#[derive(Table)]
#[table(name = "test", ident = tests)]
struct Test {
    #[column(primary_key)]
    id: String,
    parent_ref: Option<String>,
}

// drizzle-orm/type-tests/pg/generated-columns.ts:37 and :68
#[derive(Table)]
#[table(name = "users")]
struct User {
    #[column(sql_type = "serial", primary_key)]
    id: i32,
    first_name: Option<String>,
    email: String,
    #[column(generated = sql!("upper({})", users.email))]
    full_name: String,
}

fn main() {
    let _ = insert(cities).columns((cities.id, cities.population));
    let _ = insert(classes).columns((classes.id, classes.class));
    let _ = insert(tests).columns((tests.parent_ref,));
    let _ = insert(users).columns((users.id, users.first_name));
}
