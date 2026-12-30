//! SQL text and parameters of `update(table).set(..).where_(..)` and its
//! `returning` forms, rendered with `to_sql()` and no database.
//!
//! Expected SQL follows Drizzle's `buildUpdateQuery`
//! (`drizzle-orm/src/pg-core/dialect.ts:195`): the `set` list in table
//! column order (`buildUpdateSet`, `:163`), then `where`, then a `returning`
//! list of unqualified columns. Drizzle's own expectation is in
//! `drizzle-orm/tests/casing/pg-to-snake.test.ts:895`.

use mizzle::prelude::*;

#[derive(Debug, Clone, Table)]
#[table(name = "users")]
struct User {
    id: i32,
    first_name: String,
    last_name: String,
    #[column(name = "AGE")]
    age: i32,
    note: Option<String>,
}

#[derive(Debug, Clone, Table)]
#[table(schema = "shop", name = "orders")]
struct Order {
    id: i64,
    total_cents: i64,
}

#[test]
fn update_sets_columns_in_table_order_as_drizzle() {
    // drizzle-orm/tests/casing/pg-to-snake.test.ts:895
    let (sql, params) = update(users)
        .set(users.age, 30)
        .set(users.first_name, "John")
        .set(users.last_name, "Doe")
        .where_(eq(users.id, 1))
        .returning_columns((users.first_name, users.age))
        .to_sql();

    assert_eq!(
        sql,
        r#"update "users" set "first_name" = $1, "last_name" = $2, "AGE" = $3 where "users"."id" = $4 returning "first_name", "AGE""#
    );
    assert_eq!(
        params,
        [
            Value::Text("John".to_owned()),
            Value::Text("Doe".to_owned()),
            Value::I32(30),
            Value::I32(1),
        ]
    );
}

#[test]
fn update_without_where_updates_every_row() {
    let (sql, params) = update(users).set(users.age, 30).to_sql();

    assert_eq!(sql, r#"update "users" set "AGE" = $1"#);
    assert_eq!(params, [Value::I32(30)]);
}

#[test]
fn setting_a_column_again_replaces_its_value() {
    let (sql, params) = update(users).set(users.age, 30).set(users.age, 31).to_sql();

    assert_eq!(sql, r#"update "users" set "AGE" = $1"#);
    assert_eq!(params, [Value::I32(31)]);
}

#[test]
fn update_sets_an_option_column_to_null() {
    let (sql, params) = update(users).set(users.note, None).to_sql();

    assert_eq!(sql, r#"update "users" set "note" = $1"#);
    assert_eq!(params, [Value::Null]);
}

#[test]
fn a_second_where_joins_the_first_with_and() {
    let (sql, params) = update(users)
        .set(users.age, 30)
        .where_(eq(users.id, 1))
        .where_(gt(users.age, 18))
        .to_sql();

    assert_eq!(
        sql,
        r#"update "users" set "AGE" = $1 where (("users"."id" = $2) and ("users"."AGE" > $3))"#
    );
    assert_eq!(params, [Value::I32(30), Value::I32(1), Value::I32(18)]);
}

#[test]
fn update_qualifies_the_table_with_its_schema() {
    let (sql, _) = update(orders)
        .set(orders.total_cents, 0)
        .where_(eq(orders.id, 7))
        .to_sql();

    assert_eq!(
        sql,
        r#"update "shop"."orders" set "total_cents" = $1 where "shop"."orders"."id" = $2"#
    );
}

#[test]
fn update_returning_lists_every_column() {
    let (sql, _) = update(orders)
        .set(orders.total_cents, 0)
        .returning()
        .to_sql();

    assert_eq!(
        sql,
        r#"update "shop"."orders" set "total_cents" = $1 returning "id", "total_cents""#
    );
}

#[test]
fn update_returning_an_untyped_sql_expression_infers_its_type() {
    let query: UpdateReturning<OrderTable, (i64,)> = update(orders)
        .set(orders.total_cents, 0)
        .returning_columns((sql!("{} * 2", orders.total_cents),));
    let (sql, _) = query.to_sql();

    assert_eq!(
        sql,
        r#"update "shop"."orders" set "total_cents" = $1 returning "total_cents" * 2"#
    );
}

#[test]
fn update_compares_a_column_with_another_column() {
    let (sql, params) = update(orders)
        .set(orders.total_cents, 0)
        .where_(gt(orders.total_cents, orders.id))
        .to_sql();

    assert_eq!(
        sql,
        r#"update "shop"."orders" set "total_cents" = $1 where "shop"."orders"."total_cents" > "shop"."orders"."id""#
    );
    assert_eq!(params, [Value::I64(0)]);
}

#[test]
fn update_sets_a_column_to_a_sql_expression() {
    let (sql, params) = update(users)
        .set(users.age, sql!("{} + {}", users.age, 1))
        .set(users.first_name, "John")
        .where_(eq(users.id, 1))
        .to_sql();

    assert_eq!(
        sql,
        r#"update "users" set "first_name" = $1, "AGE" = "users"."AGE" + $2 where "users"."id" = $3"#
    );
    assert_eq!(
        params,
        [Value::Text("John".to_owned()), Value::I32(1), Value::I32(1),]
    );
}

#[test]
fn update_sets_a_column_to_a_typed_sql_expression() {
    let (sql, params) = update(orders)
        .set(orders.total_cents, sql!(i64, "{} * 2", orders.total_cents))
        .to_sql();

    assert_eq!(
        sql,
        r#"update "shop"."orders" set "total_cents" = "shop"."orders"."total_cents" * 2"#
    );
    assert_eq!(params, []);
}
