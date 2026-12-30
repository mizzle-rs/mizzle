//! SQL text of joins, rendered with `to_sql()` and no database.
//!
//! Expected SQL follows Drizzle's renderer: a query with joins qualifies
//! every column of its select list (`drizzle-orm/src/pg-core/dialect.ts:269`,
//! `isSingleTable` false), and each join renders as
//! `<type> join <table> on <condition>` after the FROM table
//! (`dialect.ts:391`).

use mizzle::StoredTable;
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
    #[table(name = "pets")]
    pub struct Pet {
        id: i32,
        owner_id: Option<i32>,
    }

    #[derive(Table)]
    #[table(schema = "shop", name = "orders")]
    pub struct Order {
        id: i64,
    }

    #[derive(Table)]
    #[table(schema = "shop", name = "lines")]
    pub struct Line {
        id: i64,
        order_id: i64,
    }
}

use tables::{CityTable, OrderTable, PetTable, UserTable, cities, lines, orders, pets, users};

const USERS_AND_CITIES: &str = r#"select "users"."id", "users"."name", "users"."city_id", "cities"."id", "cities"."name" from "users""#;

#[test]
fn inner_join_qualifies_every_column_of_both_tables() {
    let (sql, params) = select(())
        .from(users)
        .inner_join(cities, eq(users.city_id, cities.id))
        .to_sql();
    assert_eq!(
        sql,
        format!(r#"{USERS_AND_CITIES} inner join "cities" on "users"."city_id" = "cities"."id""#)
    );
    assert_eq!(params, []);
}

#[test]
fn left_right_and_full_join_render_their_join_type() {
    let (left, _) = select(())
        .from(users)
        .left_join(cities, eq(users.city_id, cities.id))
        .to_sql();
    let (right, _) = select(())
        .from(users)
        .right_join(cities, eq(users.city_id, cities.id))
        .to_sql();
    let (full, _) = select(())
        .from(users)
        .full_join(cities, eq(users.city_id, cities.id))
        .to_sql();
    let on = r#""cities" on "users"."city_id" = "cities"."id""#;
    assert_eq!(left, format!("{USERS_AND_CITIES} left join {on}"));
    assert_eq!(right, format!("{USERS_AND_CITIES} right join {on}"));
    assert_eq!(full, format!("{USERS_AND_CITIES} full join {on}"));
}

// drizzle-orm/type-tests/pg/select.ts:100 and result-parity.ts:116
#[test]
fn cross_join_has_no_condition() {
    let query: Select<(UserTable, CityTable)> = select(()).from(users).cross_join(cities);
    assert_eq!(
        query.to_sql().0,
        format!(r#"{USERS_AND_CITIES} cross join "cities""#)
    );
}

// drizzle-orm/type-tests/pg/select.ts:196
#[test]
fn cross_join_lists_columns_of_both_tables() {
    let query = select((users.id, cities.id, cities.name))
        .from(users)
        .cross_join(cities);
    assert_eq!(
        query.to_sql().0,
        r#"select "users"."id", "cities"."id", "cities"."name" from "users" cross join "cities""#
    );
}

#[test]
fn cross_join_between_other_joins_keeps_their_options() {
    let query: Select<(UserTable, Option<CityTable>, PetTable, Option<OrderTable>)> = select(())
        .from(users)
        .left_join(cities, eq(users.city_id, cities.id))
        .cross_join(pets)
        .left_join(orders, eq(orders.id, 1));
    assert!(query.to_sql().0.ends_with(
        r#" on "users"."city_id" = "cities"."id" cross join "pets" left join "shop"."orders" on "shop"."orders"."id" = $1"#
    ));
}

// drizzle-orm/type-tests/pg/subquery.ts:197
#[test]
fn a_generic_function_cross_joins_any_table() {
    fn user_ids_beside<T: StoredTable>(
        table: T,
    ) -> Select<(UserTable, T), (), (Column<UserTable, i32>,)> {
        select((users.id,)).from(users).cross_join(table)
    }
    assert_eq!(
        user_ids_beside(cities).to_sql().0,
        r#"select "users"."id" from "users" cross join "cities""#
    );
}

#[test]
fn join_renders_schema_qualified_tables_and_columns() {
    let (sql, _) = select(())
        .from(orders)
        .left_join(lines, eq(lines.order_id, orders.id))
        .to_sql();
    assert_eq!(
        sql,
        r#"select "shop"."orders"."id", "shop"."lines"."id", "shop"."lines"."order_id" from "shop"."orders" left join "shop"."lines" on "shop"."lines"."order_id" = "shop"."orders"."id""#
    );
}

// The keys of Drizzle's `orderBy(usersTable.name, citiesTable.name)`
// (`integration-tests/tests/pg/common-pt2.ts:2970`).
#[test]
fn order_by_after_a_join_takes_plain_columns_of_both_tables() {
    let query = || {
        select(())
            .from(users)
            .left_join(cities, eq(users.city_id, cities.id))
    };
    let joined =
        format!(r#"{USERS_AND_CITIES} left join "cities" on "users"."city_id" = "cities"."id""#);

    let (second_table, _) = query().order_by(cities.name).to_sql();
    assert_eq!(
        second_table,
        format!(r#"{joined} order by "cities"."name""#)
    );

    let (both, _) = query().order_by((users.name, cities.name)).to_sql();
    assert_eq!(
        both,
        format!(r#"{joined} order by "users"."name", "cities"."name""#)
    );
}

#[test]
fn order_by_after_a_join_takes_sql_over_both_tables() {
    let (sql, _) = select(())
        .from(users)
        .left_join(cities, eq(users.city_id, cities.id))
        .order_by(desc(sql!(
            String,
            "coalesce({}, {})",
            cities.name,
            users.name
        )))
        .to_sql();
    assert_eq!(
        sql,
        format!(
            r#"{USERS_AND_CITIES} left join "cities" on "users"."city_id" = "cities"."id" order by coalesce("cities"."name", "users"."name") desc"#
        )
    );
}

#[test]
fn clauses_after_a_join_take_columns_of_both_tables() {
    let (sql, params) = select(())
        .from(users)
        .left_join(cities, eq(users.city_id, cities.id))
        .where_(and([eq(cities.name, "Paris"), gt(users.id, 1)]))
        .order_by(asc(cities.name))
        .limit(10)
        .offset(5)
        .to_sql();
    assert_eq!(
        sql,
        format!(
            r#"{USERS_AND_CITIES} left join "cities" on "users"."city_id" = "cities"."id" where (("cities"."name" = $1) and ("users"."id" > $2)) order by "cities"."name" asc limit $3 offset $4"#
        )
    );
    assert_eq!(
        params,
        [
            Value::Text("Paris".to_owned()),
            Value::I32(1),
            Value::I64(10),
            Value::I64(5),
        ]
    );
}

#[test]
fn on_condition_parameters_come_before_where_parameters() {
    let (sql, params) = select(())
        .from(users)
        .inner_join(
            cities,
            and([eq(users.city_id, cities.id), eq(cities.name, "Paris")]),
        )
        .where_(eq(users.name, "John"))
        .to_sql();
    assert_eq!(
        sql,
        format!(
            r#"{USERS_AND_CITIES} inner join "cities" on (("users"."city_id" = "cities"."id") and ("cities"."name" = $1)) where "users"."name" = $2"#
        )
    );
    assert_eq!(
        params,
        [
            Value::Text("Paris".to_owned()),
            Value::Text("John".to_owned())
        ]
    );
}

#[test]
fn the_from_set_marks_the_tables_an_outer_join_can_leave_null() {
    let _inner: Select<(UserTable, CityTable)> = select(())
        .from(users)
        .inner_join(cities, eq(users.city_id, cities.id));
    let _left: Select<(UserTable, Option<CityTable>)> = select(())
        .from(users)
        .left_join(cities, eq(users.city_id, cities.id));
    let _right: Select<(Option<UserTable>, CityTable)> = select(())
        .from(users)
        .right_join(cities, eq(users.city_id, cities.id));
    let _full: Select<(Option<UserTable>, Option<CityTable>)> = select(())
        .from(users)
        .full_join(cities, eq(users.city_id, cities.id));
}

#[test]
fn a_where_before_a_join_is_kept_by_a_where_after_it() {
    let (sql, params) = select(())
        .from(users)
        .where_(eq(users.name, "John"))
        .left_join(cities, eq(users.city_id, cities.id))
        .where_(eq(cities.name, "Paris"))
        .to_sql();

    assert!(
        sql.ends_with(r#" where (("users"."name" = $1) and ("cities"."name" = $2))"#),
        "{sql}"
    );
    assert_eq!(
        params,
        [
            Value::Text("John".to_owned()),
            Value::Text("Paris".to_owned())
        ]
    );
}

#[test]
fn a_condition_built_away_from_a_join_names_its_from_set() {
    let in_paris: Condition<(UserTable, Option<CityTable>)> = eq(cities.name, "Paris");
    let (sql, _) = select(())
        .from(users)
        .left_join(cities, eq(users.city_id, cities.id))
        .where_(in_paris)
        .to_sql();
    assert!(sql.ends_with(r#" where "cities"."name" = $1"#), "{sql}");
}

const USERS_CITIES_AND_PETS: &str = r#"select "users"."id", "users"."name", "users"."city_id", "cities"."id", "cities"."name", "pets"."id", "pets"."owner_id" from "users""#;

#[test]
fn a_third_table_joins_onto_a_joined_select() {
    let (sql, params) = select(())
        .from(users)
        .inner_join(cities, eq(users.city_id, cities.id))
        .left_join(pets, and([eq(pets.owner_id, users.id), gt(pets.id, 1)]))
        .where_(eq(cities.name, "Paris"))
        .order_by(asc(pets.id))
        .to_sql();
    assert_eq!(
        sql,
        format!(
            r#"{USERS_CITIES_AND_PETS} inner join "cities" on "users"."city_id" = "cities"."id" left join "pets" on (("pets"."owner_id" = "users"."id") and ("pets"."id" > $1)) where "cities"."name" = $2 order by "pets"."id" asc"#
        )
    );
    assert_eq!(params, [Value::I32(1), Value::Text("Paris".to_owned())]);
}

/// Drizzle's `joinsNotNullableMap` (`pg-core/query-builders/select.ts:356`):
/// `left` makes the new table nullable, `inner` keeps the earlier ones as
/// they are, `right` makes every earlier table nullable, `full` all of them.
#[test]
fn right_and_full_joins_make_every_earlier_table_optional() {
    let _left_then_inner: Select<(UserTable, Option<CityTable>, PetTable)> = select(())
        .from(users)
        .left_join(cities, eq(users.city_id, cities.id))
        .inner_join(pets, eq(pets.owner_id, users.id));
    let _left_then_right: Select<(Option<UserTable>, Option<CityTable>, PetTable)> = select(())
        .from(users)
        .left_join(cities, eq(users.city_id, cities.id))
        .right_join(pets, eq(pets.owner_id, users.id));
    let _inner_then_full: Select<(Option<UserTable>, Option<CityTable>, Option<PetTable>)> =
        select(())
            .from(users)
            .inner_join(cities, eq(users.city_id, cities.id))
            .full_join(pets, eq(pets.owner_id, users.id));
    // `type-tests/pg/select.ts:376`: a full join, then a right join.
    let _full_then_right: Select<(Option<UserTable>, Option<CityTable>, PetTable)> = select(())
        .from(users)
        .full_join(cities, eq(users.city_id, cities.id))
        .right_join(pets, eq(pets.owner_id, users.id));
}

#[test]
fn a_condition_built_away_from_a_three_table_join_names_its_from_set() {
    let owned: Condition<(UserTable, CityTable, Option<PetTable>)> = is_not_null(pets.owner_id);
    let (sql, _) = select(())
        .from(users)
        .inner_join(cities, eq(users.city_id, cities.id))
        .left_join(pets, eq(pets.owner_id, users.id))
        .where_(owned)
        .to_sql();
    assert!(
        sql.ends_with(r#" where ("pets"."owner_id" is not null)"#),
        "{sql}"
    );
}
