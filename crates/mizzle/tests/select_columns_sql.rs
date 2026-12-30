//! A select with a column list, `select((a, b))`: the SQL text, rendered
//! with `to_sql()` and no database, and the row type the list gives.
//!
//! Expected SQL follows Drizzle's `buildSelection`
//! (`drizzle-orm/src/pg-core/dialect.ts:245`): columns are unqualified in a
//! query from one table, and qualified after a join.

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
        text: Option<String>,
    }

    #[derive(Table)]
    #[table(name = "cities_table", ident = cities)]
    pub struct City {
        id: i32,
        name: String,
    }

    #[derive(Table)]
    #[table(name = "classes_table", ident = classes)]
    pub struct Class {
        id: i32,
    }

    #[derive(Table)]
    #[table(schema = "shop", name = "orders")]
    pub struct Order {
        id: i64,
        total_cents: i64,
    }
}

use tables::{CityTable, cities, classes, orders, users};

/// Drizzle's `alias(cities, 'city')`.
#[derive(Debug)]
enum City {}

impl Alias for City {
    const NAME: &'static str = "city";
}

#[expect(non_upper_case_globals, reason = "a table value, like `cities`")]
const city: CityTable<City> = cities.alias();

// The list comes before the joins, and the finished query decides its types.
#[test]
fn a_later_join_decides_what_a_listed_column_reads_as() {
    let ids = (users.id, cities.id);

    let inner = select(ids)
        .from(users)
        .inner_join(cities, eq(cities.id, users.id));
    let left = select(ids)
        .from(users)
        .left_join(cities, eq(cities.id, users.id));
    let right = select(ids)
        .from(users)
        .right_join(cities, eq(cities.id, users.id));

    assert_row::<(i32, i32), _, _, _>(&inner);
    assert_row::<(i32, Option<i32>), _, _, _>(&left);
    assert_row::<(Option<i32>, i32), _, _, _>(&right);
}

#[test]
fn columns_of_one_table_render_unqualified_in_list_order() {
    let query = select((orders.total_cents, orders.id))
        .from(orders)
        .where_(gt(orders.total_cents, 1000))
        .order_by(orders.id)
        .limit(10);
    assert_row::<(i64, i64), _, _, _>(&query);

    let (sql, params) = query.to_sql();
    assert_eq!(
        sql,
        r#"select "total_cents", "id" from "shop"."orders" where "shop"."orders"."total_cents" > $1 order by "shop"."orders"."id" limit $2"#
    );
    assert_eq!(params, [Value::I64(1000), Value::I64(10)]);
}

#[test]
fn parameters_of_the_list_are_numbered_before_those_of_the_joins_and_where() {
    let (sql, params) = select((sql!(i32, "{} + {}", users.id, 1), cities.name))
        .from(users)
        .inner_join(cities, eq(cities.id, 2))
        .where_(eq(users.id, 3))
        .to_sql();
    assert_eq!(
        sql,
        r#"select "users_table"."id" + $1, "cities_table"."name" from "users_table" inner join "cities_table" on "cities_table"."id" = $2 where "users_table"."id" = $3"#
    );
    assert_eq!(params, [Value::I32(1), Value::I32(2), Value::I32(3)]);
}

#[test]
fn an_expression_over_one_table_renders_its_columns_unqualified() {
    let (sql, _) = select((sql!(String, "upper({})", cities.name),))
        .from(cities)
        .to_sql();
    assert_eq!(sql, r#"select upper("name") from "cities_table""#);
}

// Drizzle writes `"id"` in the subquery too (`dialect.ts:334`), which Postgres reads
// as a column of the subquery's own table (decision #176).
#[test]
fn a_column_in_a_subquery_written_by_hand_keeps_its_table() {
    let orders_of_city = sql!(
        i64,
        "(SELECT count(*) from shop.orders where city_id = {})",
        cities.id
    );
    let (sql, _) = select((
        cities.id,
        orders_of_city.clone().as_("orders"),
        sql!(String, "upper({})", cities.name),
    ))
    .from(cities)
    .to_sql();
    assert_eq!(
        sql,
        r#"select "id", (SELECT count(*) from shop.orders where city_id = "cities_table"."id") as "orders", upper("name") from "cities_table""#
    );

    let (sql, _) = delete(cities)
        .returning_columns((cities.id, orders_of_city))
        .to_sql();
    assert_eq!(
        sql,
        r#"delete from "cities_table" returning "id", (SELECT count(*) from shop.orders where city_id = "cities_table"."id")"#
    );
}

// drizzle-orm/type-tests/pg/select.ts:120
#[test]
fn left_join_flat() {
    let query = select((users.id, users.text, city.id, city.name))
        .from(users)
        .left_join(city, eq(users.id, city.id));
    assert_row::<(i32, Option<String>, Option<i32>, Option<String>), _, _, _>(&query);

    let (sql, _) = query.to_sql();
    assert_eq!(
        sql,
        r#"select "users_table"."id", "users_table"."text", "city"."id", "city"."name" from "users_table" left join "cities_table" "city" on "users_table"."id" = "city"."id""#
    );
}

// drizzle-orm/type-tests/pg/select.ts:139
#[test]
fn right_join_flat() {
    let query = select((users.id, users.text, city.id, city.name))
        .from(users)
        .right_join(city, eq(users.id, city.id));
    assert_row::<(Option<i32>, Option<String>, i32, String), _, _, _>(&query);
}

// drizzle-orm/type-tests/pg/select.ts:158
#[test]
fn inner_join_flat() {
    let query = select((users.id, users.text, city.id, city.name))
        .from(users)
        .inner_join(city, eq(users.id, city.id));
    assert_row::<(i32, Option<String>, i32, String), _, _, _>(&query);
}

// drizzle-orm/type-tests/pg/select.ts:177
#[test]
fn full_join_flat() {
    let query = select((users.id, users.text, city.id, city.name))
        .from(users)
        .full_join(city, eq(users.id, city.id));
    assert_row::<(Option<i32>, Option<String>, Option<i32>, Option<String>), _, _, _>(&query);
}

// drizzle-orm/type-tests/pg/select.ts:505
#[test]
fn text_select() {
    let query = select((users.text,)).from(users);
    assert_row::<(Option<String>,), _, _, _>(&query);
}

// The joins of Drizzle's `join3` (`type-tests/pg/select.ts:382`), whose
// groups are flat here.
#[test]
fn a_later_right_join_makes_every_earlier_column_optional() {
    let query = select((users.id, cities.id, classes.id))
        .from(users)
        .full_join(cities, eq(users.id, cities.id))
        .right_join(classes, eq(users.id, classes.id));
    assert_row::<(Option<i32>, Option<i32>, i32), _, _, _>(&query);
}

#[test]
fn an_expression_keeps_the_type_it_names_after_an_outer_join() {
    let query = select((
        sql!(String, "coalesce({}, 'none')", cities.name),
        sql!(Option<String>, "upper({})", cities.name),
    ))
    .from(users)
    .left_join(cities, eq(users.id, cities.id));
    assert_row::<(String, Option<String>), _, _, _>(&query);
}
