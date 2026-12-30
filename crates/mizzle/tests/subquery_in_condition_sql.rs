//! Subqueries in conditions: the SQL text and parameters, rendered with
//! `to_sql()` and no database.
//!
//! Drizzle renders a nested query in parentheses
//! (`drizzle-orm/src/sql/sql.ts:370`), after `exists` and `in`
//! (`drizzle-orm/src/sql/expressions/conditions.ts:298`, `:423`).

use mizzle::prelude::*;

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

    #[derive(Table)]
    #[table(schema = "shop", name = "orders")]
    pub struct Order {
        id: i64,
        user_id: i32,
        city_id: Option<i32>,
    }
}

use tables::{UserTable, cities, orders, users};

struct Other;

impl Alias for Other {
    const NAME: &'static str = "other";
}

const OTHER: UserTable<Other> = users.alias();

/// What follows `where ` in the query.
fn where_text(sql: &str) -> &str {
    sql.split_once(" where ").map_or("", |(_, after)| after)
}

// drizzle-orm/type-tests/pg/select.ts:399
#[test]
fn exists_with_a_correlated_subquery() {
    let (sql, params) = select(())
        .from(users)
        .where_(exists(
            select(())
                .from(cities)
                .correlated_with(users)
                .where_(eq(users.city_id, cities.id)),
        ))
        .to_sql();

    assert_eq!(
        sql,
        r#"select "id", "name", "city_id" from "users" where exists (select "cities"."id", "cities"."name" from "cities" where "users"."city_id" = "cities"."id")"#
    );
    assert!(params.is_empty());
}

// drizzle-orm/type-tests/pg/select.ts:456
#[test]
fn not_exists_with_a_subquery_of_its_own() {
    let (sql, _) = select(())
        .from(cities)
        .where_(not_exists(select((users.id,)).from(users)))
        .to_sql();

    assert_eq!(
        where_text(&sql),
        r#"not exists (select "users"."id" from "users")"#
    );
}

// Without the parentheses Postgres reads `not ((exists (..)) is null)`, which every
// row matches (decision #177).
#[test]
fn not_exists_as_an_operand_gets_parentheses() {
    let every_order = || select((orders.id,)).from(orders);
    let (sql, _) = delete(users)
        .where_(is_null(not_exists(every_order())))
        .to_sql();
    assert_eq!(
        where_text(&sql),
        r#"((not exists (select "shop"."orders"."id" from "shop"."orders")) is null)"#
    );

    let (sql, _) = delete(users)
        .where_(is_null(exists(every_order())))
        .to_sql();
    assert_eq!(
        where_text(&sql),
        r#"(exists (select "shop"."orders"."id" from "shop"."orders") is null)"#
    );
}

// drizzle-orm/type-tests/pg/select.ts:447, :450
#[test]
fn in_array_and_not_in_array_of_a_subquery() {
    let user_ids = || select((orders.user_id,)).from(orders);

    let (sql, _) = select(())
        .from(users)
        .where_(in_array(users.id, user_ids()))
        .to_sql();
    assert_eq!(
        where_text(&sql),
        r#""users"."id" in (select "shop"."orders"."user_id" from "shop"."orders")"#
    );

    let (sql, _) = select(())
        .from(users)
        .where_(not_in_array(users.id, user_ids()))
        .to_sql();
    assert_eq!(
        where_text(&sql),
        r#""users"."id" not in (select "shop"."orders"."user_id" from "shop"."orders")"#
    );
}

#[test]
fn in_array_of_a_subquery_ignores_nullability() {
    let city_ids = select((cities.id,)).from(cities);
    let nullable_column = select(())
        .from(users)
        .where_(in_array(users.city_id, city_ids));
    assert_eq!(
        where_text(&nullable_column.to_sql().0),
        r#""users"."city_id" in (select "cities"."id" from "cities")"#
    );

    let used_city_ids = select((users.city_id,)).from(users);
    let nullable_list = select(())
        .from(cities)
        .where_(in_array(cities.id, used_city_ids));
    assert_eq!(
        where_text(&nullable_list.to_sql().0),
        r#""cities"."id" in (select "users"."city_id" from "users")"#
    );

    let used_city_ids = select((orders.city_id,)).from(orders);
    let both_nullable = select(())
        .from(users)
        .where_(in_array(users.city_id, used_city_ids));
    assert_eq!(
        where_text(&both_nullable.to_sql().0),
        r#""users"."city_id" in (select "shop"."orders"."city_id" from "shop"."orders")"#
    );
}

#[test]
fn parameters_are_numbered_through_the_subquery() {
    let (sql, params) = select(())
        .from(users)
        .where_(and([
            eq(users.name, "John"),
            in_array(
                users.id,
                select((orders.user_id,))
                    .from(orders)
                    .where_(gt(orders.id, 5))
                    .order_by(orders.id)
                    .limit(3),
            ),
            eq(users.id, 9),
        ]))
        .limit(1)
        .to_sql();

    assert_eq!(
        where_text(&sql),
        r#"(("users"."name" = $1) and ("users"."id" in (select "shop"."orders"."user_id" from "shop"."orders" where "shop"."orders"."id" > $2 order by "shop"."orders"."id" limit $3)) and ("users"."id" = $4)) limit $5"#
    );
    assert_eq!(
        params,
        [
            Value::Text("John".to_owned()),
            Value::I64(5),
            Value::I64(3),
            Value::I32(9),
            Value::I64(1),
        ]
    );
}

#[test]
fn a_correlated_subquery_can_join_group_and_filter_groups() {
    let (sql, _) = select(())
        .from(cities)
        .where_(exists(
            select((users.id,))
                .from(users)
                .inner_join(orders, eq(orders.user_id, users.id))
                .correlated_with(cities)
                .where_(eq(users.city_id, cities.id))
                .group_by(users.id)
                .having(gt(count(), 2)),
        ))
        .to_sql();

    assert_eq!(
        where_text(&sql),
        r#"exists (select "users"."id" from "users" inner join "shop"."orders" on "shop"."orders"."user_id" = "users"."id" where "users"."city_id" = "cities"."id" group by "users"."id" having count(*) > $1)"#
    );
}

#[test]
fn a_subquery_in_a_subquery_reaches_the_outermost_table() {
    let (sql, _) = select(())
        .from(users)
        .where_(exists(
            select(())
                .from(cities)
                .correlated_with(users)
                .where_(exists(
                    select(())
                        .from(orders)
                        .correlated_with(users)
                        .correlated_with(cities)
                        .where_(and([
                            eq(orders.user_id, users.id),
                            eq(orders.city_id, cities.id),
                        ])),
                )),
        ))
        .to_sql();

    assert_eq!(
        where_text(&sql),
        r#"exists (select "cities"."id", "cities"."name" from "cities" where exists (select "shop"."orders"."id", "shop"."orders"."user_id", "shop"."orders"."city_id" from "shop"."orders" where (("shop"."orders"."user_id" = "users"."id") and ("shop"."orders"."city_id" = "cities"."id"))))"#
    );
}

#[test]
fn a_subquery_reads_the_outer_table_again_under_an_alias() {
    let (sql, _) = select(())
        .from(users)
        .where_(exists(
            select(())
                .from(OTHER)
                .correlated_with(users)
                .where_(and([eq(OTHER.name, users.name), ne(OTHER.id, users.id)])),
        ))
        .to_sql();

    assert_eq!(
        where_text(&sql),
        r#"exists (select "other"."id", "other"."name", "other"."city_id" from "users" "other" where (("other"."name" = "users"."name") and ("other"."id" <> "users"."id")))"#
    );
}

// Drizzle renders the plain column as `"id"`, which Postgres reads as
// `"cities"."id"`: the subquery then returns the wrong values.
#[test]
fn an_outer_column_in_the_list_of_a_subquery_keeps_its_table() {
    let (sql, _) = select(())
        .from(users)
        .where_(in_array(
            users.id,
            select((users.id,))
                .from(cities)
                .correlated_with(users)
                .where_(eq(cities.id, users.city_id)),
        ))
        .to_sql();

    assert_eq!(
        where_text(&sql),
        r#""users"."id" in (select "users"."id" from "cities" where "cities"."id" = "users"."city_id")"#
    );
}

// A list of one table has unqualified columns, but not inside a subquery:
// `"user_id" = "id"` would compare two columns of `orders`.
#[test]
fn a_subquery_in_a_column_list_keeps_its_tables() {
    let has_orders = || {
        exists(
            select((orders.id,))
                .from(orders)
                .correlated_with(users)
                .where_(eq(orders.user_id, users.id)),
        )
    };
    let expected = r#""id", exists (select "shop"."orders"."id" from "shop"."orders" where "shop"."orders"."user_id" = "users"."id")"#;

    let query = select((users.id, has_orders())).from(users);
    assert_eq!(
        query.to_sql().0,
        format!(r#"select {expected} from "users""#)
    );

    let (sql, _) = delete(users)
        .where_(eq(users.id, 1))
        .returning_columns((users.id, has_orders()))
        .to_sql();
    assert_eq!(
        sql,
        format!(r#"delete from "users" where "users"."id" = $1 returning {expected}"#)
    );
}

#[test]
fn update_and_delete_filter_by_a_subquery() {
    let without_orders = || {
        not_exists(
            select(())
                .from(orders)
                .correlated_with(users)
                .where_(eq(orders.user_id, users.id)),
        )
    };
    let expected = r#"not exists (select "shop"."orders"."id", "shop"."orders"."user_id", "shop"."orders"."city_id" from "shop"."orders" where "shop"."orders"."user_id" = "users"."id")"#;

    let (sql, _) = delete(users).where_(without_orders()).to_sql();
    assert_eq!(sql, format!(r#"delete from "users" where {expected}"#));

    let (sql, _) = update(users)
        .set(users.name, "idle")
        .where_(without_orders())
        .to_sql();
    assert_eq!(
        sql,
        format!(r#"update "users" set "name" = $1 where {expected}"#)
    );
}
