//! Which columns an insert can leave out, Drizzle's `$inferInsert`: those that are
//! an `Option` and those that Postgres fills. The inserts that leave out another
//! one are in `compile_fail/insert_columns_without_a_required_column_of_a_model.rs`.

use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "cities_table", ident = cities)]
struct City {
    #[column(sql_type = "smallserial", primary_key)]
    id: i16,
    name: String,
    #[column(default = Some(0))]
    population: Option<i32>,
}

// drizzle-orm/type-tests/pg/tables.ts:134
#[test]
fn a_serial_and_an_option_can_be_left_out() {
    let (sql, _) = insert(cities)
        .columns((cities.name,))
        .values(("Berlin",))
        .to_sql();
    assert_eq!(sql, r#"insert into "cities_table" ("name") values ($1)"#);
}

#[derive(Table)]
#[table(name = "classes_table", ident = classes)]
struct Class {
    #[column(sql_type = "serial", primary_key)]
    id: i32,
    class: Option<String>,
    sub_class: String,
}

// drizzle-orm/type-tests/pg/tables.ts:148
#[test]
fn only_the_column_that_is_not_an_option_is_required() {
    let (sql, _) = insert(classes)
        .columns((classes.sub_class,))
        .values(("B",))
        .to_sql();
    assert_eq!(
        sql,
        r#"insert into "classes_table" ("sub_class") values ($1)"#
    );
}

#[derive(Table)]
#[table(name = "test", ident = tests)]
struct Test {
    #[column(primary_key)]
    id: String,
    #[column(name = "parentRef")]
    parent_ref: Option<String>,
}

// drizzle-orm/type-tests/pg/tables.ts:934
#[test]
fn a_primary_key_without_a_default_is_required() {
    let (sql, _) = insert(tests).columns((tests.id,)).values(("a",)).to_sql();
    assert_eq!(sql, r#"insert into "test" ("id") values ($1)"#);
}

#[derive(Table)]
#[table(name = "users")]
struct User {
    #[column(sql_type = "SERIAL", primary_key)]
    id: i32,
    first_name: Option<String>,
    last_name: Option<String>,
    email: String,
    #[column(generated = sql!("concat_ws(first_name, ' ', last_name)"))]
    full_name: String,
    #[column(generated = sql!("upper({})", users.first_name))]
    upper_name: Option<String>,
}

// drizzle-orm/type-tests/pg/generated-columns.ts:37 and :68
#[test]
fn a_generated_column_can_be_left_out() {
    let (sql, _) = insert(users)
        .columns((users.email,))
        .values(("john@example.com",))
        .to_sql();
    assert_eq!(sql, r#"insert into "users" ("email") values ($1)"#);
}

#[derive(Clone, IntoValue, FromValue)]
struct ManagerId(Option<i64>);

#[derive(Table)]
#[table(name = "employees")]
struct Employee {
    #[column(generated_always_as_identity)]
    id: i64,
    #[column(generated_by_default_as_identity)]
    number: i32,
    #[column(sql_type = "bigserial")]
    badge: i64,
    #[column(default = sql!("now()"), sql_type = "timestamp with time zone")]
    hired_at: String,
    manager_id: ManagerId,
    name: String,
}

#[test]
fn what_postgres_fills_and_a_newtype_of_an_option_can_be_left_out() {
    let (sql, _) = insert(employees)
        .columns((employees.name,))
        .values(("Jane",))
        .to_sql();
    assert_eq!(sql, r#"insert into "employees" ("name") values ($1)"#);
}

// `Option` says that the insert may leave the key out. Postgres refuses it when the key
// has no default.
#[derive(Table)]
#[table(name = "notes")]
struct Note {
    #[column(primary_key)]
    id: Option<i32>,
    text: String,
}

#[test]
fn a_primary_key_that_is_an_option_can_be_listed_or_left_out() {
    let (listed, _) = insert(notes)
        .columns((notes.id, notes.text))
        .values((Some(1), "a"))
        .to_sql();
    assert_eq!(
        listed,
        r#"insert into "notes" ("id", "text") values ($1, $2)"#
    );

    let (left_out, _) = insert(notes).columns((notes.text,)).values(("a",)).to_sql();
    assert_eq!(left_out, r#"insert into "notes" ("text") values ($1)"#);
}

// A column with a default is a column like any other for `set`.
#[test]
fn set_writes_a_column_with_a_default() {
    let (sql, _) = update(cities).set(cities.population, Some(1)).to_sql();
    assert_eq!(sql, r#"update "cities_table" set "population" = $1"#);
}
