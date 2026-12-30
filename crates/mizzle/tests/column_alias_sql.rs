//! `as_`: naming a selected column or expression, and sorting by that name.
//! The SQL text, rendered with `to_sql()` and no database, and the row types.
//!
//! Expected SQL follows `drizzle-orm/src/pg-core/dialect.ts:267`: the name
//! follows the field in the select list, and stands for it in `order by`.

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

#[test]
fn named_column_is_selected_and_sorted_by() {
    let user_name = users.name.as_("user_name");
    let query = select((users.id, user_name))
        .from(users)
        .order_by(user_name);
    assert_row::<(i32, String), _, _, _>(&query);

    assert_eq!(
        query.to_sql().0,
        r#"select "id", "name" as "user_name" from "users" order by "user_name""#
    );
}

#[test]
fn named_expression_keeps_its_parameters_in_the_list() {
    let greeting = sql!(String, "{} || {}", "Hi ", users.name).as_("greeting");
    let query = select((greeting.clone(),))
        .from(users)
        .where_(gt(users.id, 1))
        .order_by((desc(greeting.clone()), asc(greeting), users.id));
    assert_row::<(String,), _, _, _>(&query);

    let (sql, params) = query.to_sql();
    assert_eq!(
        sql,
        r#"select $1 || "name" as "greeting" from "users" where "users"."id" > $2 order by "greeting" desc, "greeting" asc, "users"."id""#
    );
    assert_eq!(params, [Value::Text("Hi ".to_owned()), Value::I32(1)]);
}

#[test]
fn named_aggregate() {
    let user_count = count().as_("user_count");
    let query = select((users.city_id, user_count.clone()))
        .from(users)
        .group_by(users.city_id)
        .order_by(desc(user_count));
    assert_row::<(Option<i32>, i64), _, _, _>(&query);

    assert_eq!(
        query.to_sql().0,
        r#"select "city_id", count(*) as "user_count" from "users" group by "users"."city_id" order by "user_count" desc"#
    );
}

#[test]
fn named_columns_of_a_join_are_qualified_and_nullable() {
    let query = select((users.id.as_("user_id"), cities.id.as_("city_id")))
        .from(users)
        .left_join(cities, eq(users.city_id, cities.id));
    assert_row::<(i32, Option<i32>), _, _, _>(&query);

    assert!(query.to_sql().0.starts_with(
        r#"select "users"."id" as "user_id", "cities"."id" as "city_id" from "users""#
    ));
}

// The group's shape is the one of integration-tests/tests/pg/common-pt1.ts:77.
#[test]
fn named_columns_in_a_group_keep_its_nullability() {
    let query = select((
        users.id,
        (cities.id.as_("city_id"), cities.name.as_("city_name")),
    ))
    .from(users)
    .left_join(cities, eq(users.city_id, cities.id));
    assert_row::<(i32, Option<(i32, String)>), _, _, _>(&query);

    assert!(query.to_sql().0.starts_with(
        r#"select "users"."id", "cities"."id" as "city_id", "cities"."name" as "city_name" from"#
    ));
}

#[test]
fn a_quote_in_the_name_is_escaped() {
    let query = select((users.id.as_("the \"id\""),)).from(users);

    assert_eq!(
        query.to_sql().0,
        r#"select "id" as "the ""id""" from "users""#
    );
}

#[test]
fn an_empty_expression_is_a_named_null() {
    let nothing: Condition<UserTable> = and([]);
    let query = select((nothing.as_("nothing"),)).from(users);

    assert_eq!(query.to_sql().0, r#"select null as "nothing" from "users""#);
}

#[test]
fn a_write_returns_a_named_column() {
    let (sql, _) = delete(users)
        .where_(eq(users.id, 1))
        .returning_columns((users.id.as_("deleted_id"),))
        .to_sql();

    assert_eq!(
        sql,
        r#"delete from "users" where "users"."id" = $1 returning "id" as "deleted_id""#
    );
}
