//! Groups and whole tables in a column list: the SQL text, rendered
//! with `to_sql()` and no database, and the row type the list gives.
//!
//! Drizzle flattens groups and tables into one select list
//! (`orderSelectedFields`, `drizzle-orm/src/utils.ts:380`) and types them in
//! `SelectPartialResult`
//! (`drizzle-orm/src/query-builders/select.types.ts:46`).

mod row_type;

use mizzle::prelude::*;
use row_type::assert_row;

#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod tables {
    use mizzle::Table;

    // The fields of Drizzle's `users` that the ported cases select
    // (`type-tests/pg/tables.ts:77`).
    #[derive(Table)]
    #[table(name = "users_table", ident = users)]
    pub struct User {
        id: i32,
        uuid: String,
        text: Option<String>,
    }

    #[derive(Table)]
    #[table(name = "cities_table", ident = cities)]
    pub struct City {
        id: i32,
        name: String,
        population: Option<i32>,
    }

    #[derive(Table)]
    #[table(name = "classes_table", ident = classes)]
    pub struct Class {
        id: i32,
    }
}

use tables::{City, CityTable, Class, User, cities, classes, users};

/// Drizzle's `alias(cities, 'city')`.
#[derive(Debug)]
enum CityAlias {}

impl Alias for CityAlias {
    const NAME: &'static str = "city";
}

/// Drizzle's `alias(cities, 'city1')`.
#[derive(Debug)]
enum City1Alias {}

impl Alias for City1Alias {
    const NAME: &'static str = "city1";
}

#[expect(non_upper_case_globals, reason = "a table value, like `cities`")]
const city: CityTable<CityAlias> = cities.alias();

#[expect(non_upper_case_globals, reason = "a table value, like `cities`")]
const city1: CityTable<City1Alias> = cities.alias();

// drizzle-orm/type-tests/pg/select.ts:219
#[test]
fn left_join_mixed() {
    let query = select((
        users.id,
        users.text,
        sql!(Option<String>, "upper({})", users.text),
        sql!(Option<String>, "{}::text || {}::text", users.id, city.id),
        (city.id, city.name),
    ))
    .from(users)
    .left_join(city, eq(users.id, city.id));
    assert_row::<
        (
            i32,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<(i32, String)>,
        ),
        _,
        _,
        _,
    >(&query);

    let (sql, _) = query.to_sql();
    assert_eq!(
        sql,
        r#"select "users_table"."id", "users_table"."text", upper("users_table"."text"), "users_table"."id"::text || "city"."id"::text, "city"."id", "city"."name" from "users_table" left join "cities_table" "city" on "users_table"."id" = "city"."id""#
    );
}

// drizzle-orm/type-tests/pg/select.ts:247
#[test]
fn left_join_mixed2() {
    let query = select((users.id, users.text, (users.uuid, cities.id)))
        .from(users)
        .left_join(cities, eq(users.id, cities.id));
    assert_row::<(i32, Option<String>, (String, Option<i32>)), _, _, _>(&query);
}

// drizzle-orm/type-tests/pg/select.ts:276
#[test]
fn join1() {
    let query = select((
        (users.id, users.text),
        (city.id, city.name, sql!(String, "upper({})", city.name)),
    ))
    .from(users)
    .left_join(city, eq(users.id, city.id));
    assert_row::<((i32, Option<String>), Option<(i32, String, String)>), _, _, _>(&query);
}

// drizzle-orm/type-tests/pg/select.ts:304
#[test]
fn join() {
    let query = select((users, cities, city, (city1.id,)))
        .from(users)
        .left_join(cities, eq(users.id, cities.id))
        .right_join(city, eq(city.id, users.id))
        .right_join(city1, eq(city1.id, users.id));
    assert_row::<(Option<User>, Option<City>, Option<City>, (i32,)), _, _, _>(&query);

    let (sql, _) = query.to_sql();
    assert!(
        sql.starts_with(
            r#"select "users_table"."id", "users_table"."uuid", "users_table"."text", "cities_table"."id", "cities_table"."name", "cities_table"."population", "city"."id", "city"."name", "city"."population", "city1"."id" from "users_table""#
        ),
        "{sql}"
    );
}

// drizzle-orm/type-tests/pg/select.ts:352
#[test]
fn join2() {
    let query = select(((users.id,), (cities.id,)))
        .from(users)
        .full_join(cities, eq(users.id, cities.id));
    assert_row::<(Option<(i32,)>, Option<(i32,)>), _, _, _>(&query);
}

// drizzle-orm/type-tests/pg/select.ts:382
#[test]
fn join3() {
    let query = select(((users.id,), (cities.id,), (classes.id,)))
        .from(users)
        .full_join(cities, eq(users.id, cities.id))
        .right_join(classes, eq(users.id, classes.id));
    assert_row::<(Option<(i32,)>, Option<(i32,)>, (i32,)), _, _, _>(&query);
}

/// Drizzle's `alias(users, 'friends')`.
#[derive(Debug)]
enum FriendsAlias {}

impl Alias for FriendsAlias {
    const NAME: &'static str = "friends";
}

// drizzle-orm/type-tests/pg/select.ts:841
#[test]
fn join4() {
    let friends = users.alias::<FriendsAlias>();
    let query = select(((users.id,), (cities.id,), classes, friends))
        .from(users)
        .inner_join(cities, sql!("{} = {}", users.id, cities.id))
        .inner_join(classes, sql!("{} = {}", cities.id, classes.id))
        .inner_join(friends, sql!("{} = {}", friends.id, users.id))
        .where_(sql!("{} > 0", users.id));
    assert_row::<((i32,), (i32,), Class, User), _, _, _>(&query);

    let (sql, _) = query.to_sql();
    assert_eq!(
        sql,
        r#"select "users_table"."id", "cities_table"."id", "classes_table"."id", "friends"."id", "friends"."uuid", "friends"."text" from "users_table" inner join "cities_table" on "users_table"."id" = "cities_table"."id" inner join "classes_table" on "cities_table"."id" = "classes_table"."id" inner join "users_table" "friends" on "friends"."id" = "users_table"."id" where "users_table"."id" > 0"#
    );
}

#[test]
fn a_group_and_a_table_of_a_single_table_query_render_unqualified() {
    let query = select((cities, (cities.id, sql!(String, "upper({})", cities.name)))).from(cities);
    assert_row::<(City, (i32, String)), _, _, _>(&query);

    let (sql, _) = query.to_sql();
    assert_eq!(
        sql,
        r#"select "id", "name", "population", "id", upper("name") from "cities_table""#
    );
}

#[test]
fn a_group_of_two_outer_joined_tables_reads_each_column_as_an_option() {
    let query = select(((cities.name, sql!(i32, "1"), classes.id),))
        .from(users)
        .left_join(cities, eq(users.id, cities.id))
        .left_join(classes, eq(users.id, classes.id));
    assert_row::<((Option<String>, i32, Option<i32>),), _, _, _>(&query);
}

#[test]
fn an_expression_first_in_a_group_does_not_hide_the_table_of_the_columns() {
    let query = select(((
        sql!(String, "upper({})", cities.name),
        cities.id,
        cities.population,
    ),))
    .from(users)
    .left_join(cities, eq(users.id, cities.id));
    assert_row::<(Option<(String, i32, Option<i32>)>,), _, _, _>(&query);
}

#[test]
fn a_group_of_expressions_is_never_optional() {
    let query = select(((sql!(Option<String>, "upper({})", cities.name),),))
        .from(users)
        .left_join(cities, eq(users.id, cities.id));
    assert_row::<((Option<String>,),), _, _, _>(&query);
}
