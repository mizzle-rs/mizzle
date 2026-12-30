//! The SQL of an insert that lists its columns and gives their values,
//! Drizzle's `insert(table, 'name').values(..)`. The first cases are the
//! statements of Drizzle's `type-tests/pg/insert.ts`, with the SQL of
//! `buildInsertQuery` (`drizzle-orm/src/pg-core/dialect.ts:629`).

use mizzle::prelude::*;

// The columns of Drizzle's `users` that the cases use
// (`type-tests/pg/tables.ts:80`).
#[derive(Table)]
#[table(name = "users_table", ident = users)]
struct User {
    #[column(sql_type = "serial", primary_key)]
    id: i32,
    home_city: i32,
    current_city: Option<i32>,
    class: String,
    array_col: Vec<String>,
}

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

// drizzle-orm/type-tests/pg/insert.ts:302 and :312
#[test]
fn values_fill_the_listed_columns() {
    let (sql, params) = insert(users)
        .columns((users.home_city, users.class, users.array_col))
        .values([(1, "A", vec![String::new()])])
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users_table" ("home_city", "class", "array_col") values ($1, $2, $3)"#
    );
    assert_eq!(params[..2], [Value::I32(1), text("A")]);
}

// drizzle-orm/type-tests/pg/insert.ts:307
#[test]
fn an_optional_column_can_be_listed() {
    let (sql, params) = insert(users)
        .columns((
            users.home_city,
            users.class,
            users.array_col,
            users.current_city,
        ))
        .values([(1, "A", vec![], Some(2)), (3, "C", vec![], None)])
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users_table" ("home_city", "class", "array_col", "current_city") values ($1, $2, $3, $4), ($5, $6, $7, $8)"#
    );
    assert_eq!(params[3], Value::I32(2));
    assert_eq!(params[7], Value::Null);
}

// drizzle-orm/type-tests/pg/insert.ts:488
#[test]
fn one_row_needs_no_list() {
    let (sql, params) = insert(users)
        .columns((users.home_city, users.class, users.array_col))
        .values((1, "A", vec![String::new()]))
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users_table" ("home_city", "class", "array_col") values ($1, $2, $3)"#
    );
    assert_eq!(params[..2], [Value::I32(1), text("A")]);
}

// drizzle-orm/type-tests/pg/insert.ts:493
#[test]
fn a_listed_column_takes_sql() {
    let (sql, params) = insert(users)
        .columns((users.home_city, users.class, users.array_col))
        .values((sql!("2 + {}", 2), sql!("default"), sql!("'{{}}'")))
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users_table" ("home_city", "class", "array_col") values (2 + $1, default, '{}')"#
    );
    assert_eq!(params, [Value::I32(2)]);
}

// drizzle-orm/type-tests/pg/insert.ts:498
#[test]
fn the_columns_keep_the_order_of_the_list() {
    let (sql, params) = insert(users)
        .columns((users.array_col, users.class, users.home_city))
        .values(vec![(vec![String::new()], "A", 1)])
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users_table" ("array_col", "class", "home_city") values ($1, $2, $3)"#
    );
    assert_eq!(params[1..], [text("A"), Value::I32(1)]);
}

#[test]
fn listed_values_take_the_clauses_of_an_insert() {
    let (sql, _) = insert(users)
        .columns((users.id, users.home_city, users.class, users.array_col))
        .values((1, 2, "A", vec![]))
        .on_conflict_do_update(DoUpdate::target(users.id).set(users.class, "C"))
        .returning_columns((users.id,))
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users_table" ("id", "home_city", "class", "array_col") values ($1, $2, $3, $4) on conflict ("id") do update set "class" = $5 returning "id""#
    );
}

// As for whole rows, an empty list inserts nothing.
#[test]
fn no_rows_render_a_select_of_no_rows() {
    let (sql, params) = insert(users)
        .columns((users.home_city, users.class, users.array_col))
        .values(Vec::<(i32, String, Vec<String>)>::new())
        .to_sql();

    assert_eq!(sql, r#"insert into "users_table" select where false"#);
    assert!(params.is_empty());
}
