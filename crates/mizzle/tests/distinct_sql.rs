//! `select distinct` and `distinct on`: the SQL text, rendered with
//! `to_sql()` and no database, and the row types.
//!
//! Expected SQL follows `drizzle-orm/src/pg-core/dialect.ts:508`. Drizzle's
//! own tests give the text of a plain `select distinct` only
//! (`integration-tests/tests/pg/replicas.test.ts:155`).

mod row_type;

use mizzle::prelude::*;
use row_type::assert_row;

#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod tables {
    use mizzle::Table;

    #[derive(Table)]
    #[table(name = "users")]
    pub struct User {
        id: i32,
        name: String,
        city_id: Option<i32>,
    }

    #[derive(Table)]
    #[table(name = "cities")]
    pub struct City {
        id: i32,
        name: String,
    }
}

use tables::{UserTable, cities, users};

// drizzle-orm/type-tests/pg/result-parity.ts:200
#[test]
fn select_distinct_reads_whole_rows() {
    let query: Select<UserTable> = select_distinct(()).from(users);

    assert_eq!(
        query.to_sql().0,
        r#"select distinct "id", "name", "city_id" from "users""#
    );
}

// drizzle-orm/type-tests/pg/result-parity.ts:190
#[test]
fn select_distinct_reads_the_listed_columns() {
    let query = select_distinct((users.name,)).from(users);
    assert_row::<(String,), _, _, _>(&query);

    assert_eq!(query.to_sql().0, r#"select distinct "name" from "users""#);
}

// drizzle-orm/type-tests/pg/result-parity.ts:195
#[test]
fn distinct_on_reads_the_listed_columns() {
    let query = select((users.id, users.city_id))
        .from(users)
        .distinct_on(users.city_id);
    assert_row::<(i32, Option<i32>), _, _, _>(&query);

    assert_eq!(
        query.to_sql().0,
        r#"select distinct on ("users"."city_id") "id", "city_id" from "users""#
    );
}

#[test]
fn distinct_on_takes_columns_and_expressions() {
    let query = select(())
        .from(users)
        .distinct_on((users.city_id, sql!(String, "lower({})", users.name)));

    assert_eq!(
        query.to_sql().0,
        r#"select distinct on ("users"."city_id", lower("users"."name")) "id", "name", "city_id" from "users""#
    );
}

#[test]
fn distinct_survives_joins_and_every_later_clause() {
    let (sql, params) = select_distinct((cities.name,))
        .from(users)
        .inner_join(cities, eq(users.city_id, cities.id))
        .where_(gt(users.id, 1))
        .order_by(cities.name)
        .limit(10)
        .to_sql();

    assert_eq!(
        sql,
        r#"select distinct "cities"."name" from "users" inner join "cities" on "users"."city_id" = "cities"."id" where "users"."id" > $1 order by "cities"."name" limit $2"#
    );
    assert_eq!(params, [Value::I32(1), Value::I64(10)]);
}

#[test]
fn distinct_on_takes_a_column_of_a_joined_table() {
    let query = select((cities.id, users.name))
        .from(users)
        .left_join(cities, eq(users.city_id, cities.id))
        .distinct_on(cities.id);

    assert_eq!(
        query.to_sql().0,
        r#"select distinct on ("cities"."id") "cities"."id", "users"."name" from "users" left join "cities" on "users"."city_id" = "cities"."id""#
    );
}

#[test]
fn parameters_in_distinct_on_come_first() {
    let (sql, params) = select(())
        .from(users)
        .where_(eq(users.name, "John"))
        .distinct_on(sql!(i32, "{} % {}", users.id, 10))
        .to_sql();

    assert_eq!(
        sql,
        r#"select distinct on ("users"."id" % $1) "id", "name", "city_id" from "users" where "users"."name" = $2"#
    );
    assert_eq!(params, [Value::I32(10), Value::Text("John".to_owned())]);
}

#[test]
fn a_second_distinct_on_replaces_the_first() {
    let query = select_distinct(())
        .from(users)
        .distinct_on(users.id)
        .distinct_on(users.name);

    assert_eq!(
        query.to_sql().0,
        r#"select distinct on ("users"."name") "id", "name", "city_id" from "users""#
    );
}

/// Rendering no `distinct on` would return every row without a word.
/// Postgres rejects the empty list, as it does Drizzle's.
#[test]
fn distinct_on_without_a_key_is_left_to_postgres() {
    let query = select(()).from(users).distinct_on(and([]));

    assert_eq!(
        query.to_sql().0,
        r#"select distinct on () "id", "name", "city_id" from "users""#
    );
}
