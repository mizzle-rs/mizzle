//! SQL text and parameters of `delete(table).where_(..)` and its
//! `returning` forms, rendered with `to_sql()` and no database.
//!
//! Expected SQL follows Drizzle's `buildDeleteQuery`
//! (`drizzle-orm/src/pg-core/dialect.ts:143`): `delete from`, the table,
//! `where`, then a `returning` list of unqualified columns. Drizzle's own
//! expectation is in `drizzle-orm/tests/casing/pg-to-snake.test.ts:909`.

use mizzle::prelude::*;

#[derive(Debug, Clone, Table)]
#[table(name = "users")]
struct User {
    id: i32,
    first_name: String,
    #[column(name = "AGE")]
    age: i32,
}

#[derive(Debug, Clone, Table)]
#[table(schema = "shop", name = "orders")]
struct Order {
    id: i64,
    total_cents: i64,
}

#[test]
fn delete_with_where_and_returning_columns_as_drizzle() {
    // drizzle-orm/tests/casing/pg-to-snake.test.ts:909
    let (sql, params) = delete(users)
        .where_(eq(users.id, 1))
        .returning_columns((users.first_name, users.age))
        .to_sql();

    assert_eq!(
        sql,
        r#"delete from "users" where "users"."id" = $1 returning "first_name", "AGE""#
    );
    assert_eq!(params, [Value::I32(1)]);
}

#[test]
fn delete_without_where_deletes_every_row() {
    let (sql, params) = delete(users).to_sql();

    assert_eq!(sql, r#"delete from "users""#);
    assert!(params.is_empty());
}

#[test]
fn a_second_where_joins_the_first_with_and() {
    let (sql, params) = delete(users)
        .where_(eq(users.id, 1))
        .where_(gt(users.age, 18))
        .to_sql();

    assert_eq!(
        sql,
        r#"delete from "users" where (("users"."id" = $1) and ("users"."AGE" > $2))"#
    );
    assert_eq!(params, [Value::I32(1), Value::I32(18)]);
}

#[test]
fn delete_qualifies_the_table_with_its_schema() {
    let (sql, _) = delete(orders).where_(gt(orders.total_cents, 1000)).to_sql();

    assert_eq!(
        sql,
        r#"delete from "shop"."orders" where "shop"."orders"."total_cents" > $1"#
    );
}

#[test]
fn delete_returning_lists_every_column() {
    let (sql, _) = delete(orders).where_(eq(orders.id, 7)).returning().to_sql();

    assert_eq!(
        sql,
        r#"delete from "shop"."orders" where "shop"."orders"."id" = $1 returning "id", "total_cents""#
    );
}

#[test]
fn delete_returning_a_sql_expression_numbers_its_parameters_after_where() {
    let (sql, params) = delete(users)
        .where_(eq(users.id, 1))
        .returning_columns((sql!(String, "{} || {}", users.first_name, "!"),))
        .to_sql();

    assert_eq!(
        sql,
        r#"delete from "users" where "users"."id" = $1 returning "first_name" || $2"#
    );
    assert_eq!(params, [Value::I32(1), Value::Text("!".to_owned())]);
}
