//! SQL text and row types of `update(table).from(..).set(..)`, rendered with
//! `to_sql()` and no database.
//!
//! Expected SQL follows Drizzle's `buildUpdateQuery`
//! (`drizzle-orm/src/pg-core/dialect.ts:195`): `set`, `from`, the joins,
//! `where`, then a `returning` list that is qualified because the query has a
//! `from`.

use mizzle::prelude::*;
use mizzle::{FromItem, SelectRow};

#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod tables {
    use mizzle::Table;

    // The fields of Drizzle's `users` that the ported cases use
    // (`type-tests/pg/tables.ts:77`).
    #[derive(Table)]
    #[table(name = "users_table", ident = users)]
    pub struct User {
        id: i32,
        home_city: i32,
        current_city: Option<i32>,
        age: i32,
    }

    #[derive(Table)]
    #[table(name = "cities_table", ident = cities)]
    pub struct City {
        id: i32,
        name: String,
    }

    #[derive(Table)]
    #[table(name = "sal_emp", ident = sal_emp)]
    pub struct SalEmp {
        name: String,
    }

    #[derive(Table)]
    #[table(schema = "shop", name = "orders")]
    pub struct Order {
        id: i64,
        city_name: String,
    }

    /// How many orders a city has.
    #[derive(Table)]
    #[table(subquery, name = "order_counts")]
    pub struct OrderCount {
        city_name: String,
        count: i64,
    }
}

use tables::{
    City, CityTable, OrderCount, OrderCountTable, SalEmp, User, UserTable, cities, order_counts,
    orders, sal_emp, users,
};

/// Compiles only when each returned row decodes into `Row`, Drizzle's
/// `Expect<Equal<..>>`.
fn assert_row<Row, T, S, R: SelectRow<S, Row = Row>>(_query: &UpdateReturning<T, R, (), S>) {}

#[test]
fn update_from_sets_a_column_of_the_other_table() {
    let (sql, params) = update(users)
        .from(cities)
        .set(users.home_city, cities.id)
        .where_(and([eq(cities.name, "Seattle"), eq(users.id, 1)]))
        .to_sql();

    assert_eq!(
        sql,
        r#"update "users_table" set "home_city" = "cities_table"."id" from "cities_table" where (("cities_table"."name" = $1) and ("users_table"."id" = $2))"#
    );
    assert_eq!(params, [Value::Text("Seattle".to_owned()), Value::I32(1)]);
}

#[test]
fn a_nullable_column_takes_a_column_that_is_not_nullable() {
    let (sql, _) = update(users)
        .from(cities)
        .set(users.current_city, cities.id)
        .to_sql();

    assert_eq!(
        sql,
        r#"update "users_table" set "current_city" = "cities_table"."id" from "cities_table""#
    );
}

#[test]
fn an_update_without_from_sets_a_column_to_another_of_its_own() {
    let (sql, _) = update(users).set(users.home_city, users.age).to_sql();

    assert_eq!(
        sql,
        r#"update "users_table" set "home_city" = "users_table"."age""#
    );
}

#[test]
fn a_later_set_and_an_expression_read_every_table() {
    let (sql, params) = update(users)
        .from(cities)
        .set(users.home_city, cities.id)
        .set(
            users.age,
            sql!("{} + length({}) + {}", users.age, cities.name, 1),
        )
        .to_sql();

    assert_eq!(
        sql,
        r#"update "users_table" set "home_city" = "cities_table"."id", "age" = "users_table"."age" + length("cities_table"."name") + $1 from "cities_table""#
    );
    assert_eq!(params, [Value::I32(1)]);
}

#[test]
fn parameters_are_numbered_through_set_join_and_where() {
    let (sql, params) = update(users)
        .from(cities)
        .left_join(orders, eq(orders.city_name, "Oslo"))
        .set(users.age, 30)
        .where_(eq(users.id, 7))
        .to_sql();

    assert_eq!(
        sql,
        r#"update "users_table" set "age" = $1 from "cities_table" left join "shop"."orders" on "shop"."orders"."city_name" = $2 where "users_table"."id" = $3"#
    );
    assert_eq!(
        params,
        [
            Value::I32(30),
            Value::Text("Oslo".to_owned()),
            Value::I32(7)
        ]
    );
}

#[test]
fn aliases_rename_both_tables() {
    enum U {}
    impl Alias for U {
        const NAME: &'static str = "u";
    }
    enum C {}
    impl Alias for C {
        const NAME: &'static str = "c";
    }
    let u = users.alias::<U>();
    let c = cities.alias::<C>();

    let (sql, _) = update(u)
        .from(c)
        .set(u.home_city, c.id)
        .where_(eq(u.id, c.id))
        .returning_columns((u.id, c.name))
        .to_sql();

    assert_eq!(
        sql,
        r#"update "users_table" "u" set "home_city" = "c"."id" from "cities_table" "c" where "u"."id" = "c"."id" returning "u"."id", "c"."name""#
    );
}

/// The updated table under another name, as in a self-join.
#[test]
fn an_update_from_an_alias_of_its_own_table() {
    enum Other {}
    impl Alias for Other {
        const NAME: &'static str = "other";
    }
    let other = users.alias::<Other>();

    let (sql, _) = update(users)
        .from(other)
        .set(users.age, other.age)
        .where_(eq(other.id, users.home_city))
        .to_sql();

    assert_eq!(
        sql,
        r#"update "users_table" set "age" = "other"."age" from "users_table" "other" where "other"."id" = "users_table"."home_city""#
    );
}

// drizzle-orm/type-tests/pg/update.ts:136
#[test]
fn returning_every_table() {
    let query = update(users).from(cities).set(users.age, 30).returning();

    assert_row::<(User, City), _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        r#"update "users_table" set "age" = $1 from "cities_table" returning "users_table"."id", "users_table"."home_city", "users_table"."current_city", "users_table"."age", "cities_table"."id", "cities_table"."name""#
    );
}

// drizzle-orm/type-tests/pg/update.ts:147, :157, :167 and :177. In Drizzle's
// types a right or full join makes the updated table's columns nullable too.
// Postgres joins only the FROM tables, so every returned row has an updated
// row, and here `User` is never an `Option`.
#[test]
fn returning_every_table_after_each_join() {
    let from_cities = || update(users).from(cities);
    let on = "sal_emp";

    let left = from_cities().left_join(sal_emp, eq(sal_emp.name, on));
    let query = left.set(users.age, 30).returning();
    assert_row::<(User, City, Option<SalEmp>), _, _, _>(&query);

    let right = from_cities().right_join(sal_emp, eq(sal_emp.name, on));
    let query = right.set(users.age, 30).returning();
    assert_row::<(User, Option<City>, SalEmp), _, _, _>(&query);
    let (sql, _) = query.to_sql();
    assert!(
        sql.contains(
            r#" from "cities_table" right join "sal_emp" on "sal_emp"."name" = $2 returning "#
        ),
        "{sql}"
    );

    let inner = from_cities().inner_join(sal_emp, eq(sal_emp.name, on));
    let query = inner.set(users.age, 30).returning();
    assert_row::<(User, City, SalEmp), _, _, _>(&query);

    let full = from_cities().full_join(sal_emp, eq(sal_emp.name, on));
    let query = full.set(users.age, 30).returning();
    assert_row::<(User, Option<City>, Option<SalEmp>), _, _, _>(&query);
}

// drizzle-orm/type-tests/pg/update.ts:193
#[test]
fn returning_columns_and_a_whole_table() {
    let query = update(users)
        .from(cities)
        .set(users.age, 30)
        .returning_columns((users.id, cities, cities.name));

    assert_row::<(i32, City, String), _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        r#"update "users_table" set "age" = $1 from "cities_table" returning "users_table"."id", "cities_table"."id", "cities_table"."name", "cities_table"."name""#
    );
}

// drizzle-orm/type-tests/pg/update.ts:210, :227, :244 and :261, with the
// updated table never nullable, as above.
#[test]
fn returning_columns_after_each_join() {
    let from_cities = || update(users).from(cities);
    let on = "sal_emp";
    let fields = || (users.id, cities, cities.name, sal_emp, sal_emp.name);

    let left = from_cities().left_join(sal_emp, eq(sal_emp.name, on));
    let query = left.set(users.age, 30).returning_columns(fields());
    assert_row::<(i32, City, String, Option<SalEmp>, Option<String>), _, _, _>(&query);

    let right = from_cities().right_join(sal_emp, eq(sal_emp.name, on));
    let query = right.set(users.age, 30).returning_columns(fields());
    assert_row::<(i32, Option<City>, Option<String>, SalEmp, String), _, _, _>(&query);

    let inner = from_cities().inner_join(sal_emp, eq(sal_emp.name, on));
    let query = inner.set(users.age, 30).returning_columns(fields());
    assert_row::<(i32, City, String, SalEmp, String), _, _, _>(&query);

    let full = from_cities().full_join(sal_emp, eq(sal_emp.name, on));
    let query = full.set(users.age, 30).returning_columns(fields());
    assert_row::<
        (
            i32,
            Option<City>,
            Option<String>,
            Option<SalEmp>,
            Option<String>,
        ),
        _,
        _,
        _,
    >(&query);
}

/// Drizzle's `returning` of an update takes groups too (`SelectedFields`),
/// also without `from`.
#[test]
fn returning_a_group() {
    let query = update(users)
        .from(cities)
        .left_join(sal_emp, eq(sal_emp.name, cities.name))
        .set(users.age, 30)
        .returning_columns((users.id, (sal_emp.name,)));
    assert_row::<(i32, Option<(String,)>), _, _, _>(&query);

    let query = update(users)
        .set(users.age, 30)
        .returning_columns((users.id, (users.age, users.home_city)));
    assert_row::<(i32, (i32, i32)), _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        r#"update "users_table" set "age" = $1 returning "id", "age", "home_city""#
    );
}

/// The number of orders with an id over `id` in each city.
fn count_orders_after(id: i64) -> Subquery<OrderCountTable> {
    select((orders.city_name, count()))
        .from(orders)
        .where_(gt(orders.id, id))
        .group_by(orders.city_name)
        .as_(order_counts)
}

const COUNT_ORDERS: &str = r#"(select "shop"."orders"."city_name", count(*) as "count" from "shop"."orders" where "shop"."orders"."id" > $2 group by "shop"."orders"."city_name") "order_counts""#;

// The parameter of the subquery is numbered between those of `set` and `where`.
#[test]
fn update_from_a_subquery() {
    let query = update(users)
        .from(count_orders_after(100))
        .set(users.age, 30)
        .set(users.home_city, sql!("{}::integer", order_counts.count))
        .where_(eq(order_counts.city_name, "Oslo"))
        .returning();

    assert_row::<(User, OrderCount), _, _, _>(&query);
    let (sql, params) = query.to_sql();
    assert_eq!(
        sql,
        format!(
            r#"update "users_table" set "home_city" = "order_counts"."count"::integer, "age" = $1 from {COUNT_ORDERS} where "order_counts"."city_name" = $3 returning "users_table"."id", "users_table"."home_city", "users_table"."current_city", "users_table"."age", "order_counts"."city_name", "order_counts"."count""#
        )
    );
    assert_eq!(
        params,
        [
            Value::I32(30),
            Value::I64(100),
            Value::Text("Oslo".to_owned())
        ]
    );
}

#[test]
fn every_join_after_from_takes_a_subquery() {
    let from_cities = || update(users).from(cities);
    let counts = || count_orders_after(100);
    let assert_joins = |sql: String, kind: &str| {
        let join = format!(
            r#" from "cities_table" {kind} join {COUNT_ORDERS} on "order_counts"."city_name" = "cities_table"."name" returning "#
        );
        assert!(sql.contains(&join), "{sql}");
    };

    let left = from_cities().left_join(counts(), eq(order_counts.city_name, cities.name));
    let query = left.set(users.age, 30).returning();
    assert_row::<(User, City, Option<OrderCount>), _, _, _>(&query);
    assert_joins(query.to_sql().0, "left");

    let right = from_cities().right_join(counts(), eq(order_counts.city_name, cities.name));
    let query = right.set(users.age, 30).returning();
    assert_row::<(User, Option<City>, OrderCount), _, _, _>(&query);
    assert_joins(query.to_sql().0, "right");

    let inner = from_cities().inner_join(counts(), eq(order_counts.city_name, cities.name));
    let query = inner.set(users.age, 30).returning();
    assert_row::<(User, City, OrderCount), _, _, _>(&query);
    assert_joins(query.to_sql().0, "inner");

    let full = from_cities().full_join(counts(), eq(order_counts.city_name, cities.name));
    let query = full.set(users.age, 30).returning();
    assert_row::<(User, Option<City>, Option<OrderCount>), _, _, _>(&query);
    assert_joins(query.to_sql().0, "full");
}

/// An update that reads any table or subquery.
fn update_from_any<F: FromItem>(
    item: F,
) -> UpdateReturning<UserTable, (i32,), (), (UserTable, F::Table)> {
    update(users)
        .from(item)
        .set(users.age, 30)
        .returning_columns((users.id,))
}

// drizzle-orm/type-tests/pg/subquery.ts:200
#[test]
fn type_update_from_a_generic_table() {
    assert_eq!(
        update_from_any(cities).to_sql().0,
        r#"update "users_table" set "age" = $1 from "cities_table" returning "users_table"."id""#
    );
    assert_eq!(
        update_from_any(count_orders_after(100)).to_sql().0,
        format!(
            r#"update "users_table" set "age" = $1 from {COUNT_ORDERS} returning "users_table"."id""#
        )
    );
}

/// Users and cities, left joined with one more table.
type UsersCitiesAnd<B> = (UserTable, CityTable, Option<B>);

/// An update that joins any table or subquery.
fn update_joined_with<F: FromItem>(
    item: F,
) -> UpdateReturning<UserTable, (i32,), (), UsersCitiesAnd<F::Table>> {
    update(users)
        .from(cities)
        .left_join(item, sql!("true"))
        .set(users.age, 30)
        .returning_columns((users.id,))
}

// drizzle-orm/type-tests/pg/subquery.ts:203, with another table in `from`:
// Postgres rejects the updated table there under its own name.
#[test]
fn type_update_joined_with_a_generic_table() {
    assert_eq!(
        update_joined_with(sal_emp).to_sql().0,
        r#"update "users_table" set "age" = $1 from "cities_table" left join "sal_emp" on true returning "users_table"."id""#
    );
    assert_eq!(
        update_joined_with(count_orders_after(100)).to_sql().0,
        format!(
            r#"update "users_table" set "age" = $1 from "cities_table" left join {COUNT_ORDERS} on true returning "users_table"."id""#
        )
    );
}
