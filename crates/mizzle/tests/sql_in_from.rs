//! A `sql!` in `from` or in a join, `sql!(..).as_table(table)`: the SQL text,
//! the parameters and the row types, rendered with `to_sql()` and no database.
//!
//! In Drizzle the text names itself, ``sql`(..) as ${sql.identifier('t2')}` ``.
//! Here the table value names it, and gives it typed columns.

mod row_type;

use mizzle::prelude::*;
use row_type::assert_row;

#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod tables {
    use mizzle::Table;

    // The tables of `type-tests/pg/select.ts:1310`.
    #[derive(Table)]
    #[table(name = "table1")]
    pub struct Table1 {
        id: i32,
        name: String,
    }

    #[derive(Table)]
    #[table(name = "table2")]
    pub struct Table2 {
        id: i32,
        age: i32,
        table1_id: i32,
    }

    // The fields of `type-tests/pg/tables.ts:77` that the ported cases use.
    #[derive(Table)]
    #[table(name = "users_table", ident = users)]
    pub struct User {
        id: i32,
        home_city: i32,
    }

    #[derive(Table)]
    #[table(name = "cities_table", ident = cities)]
    pub struct City {
        id: i32,
        name: String,
    }

    #[derive(Table)]
    #[table(subquery, name = "cities_sq")]
    pub struct CityId {
        id: i32,
    }

    /// The rows of `generate_series`, whose column has the name of its table.
    #[derive(Table)]
    #[table(subquery, name = "number")]
    pub struct Number {
        number: i32,
    }
}

use tables::{
    Number, Table1, Table2, Table2Table, cities, cities_sq, number, table1, table2, users,
};

struct T2;

impl Alias for T2 {
    const NAME: &'static str = "t2";
}

/// Drizzle's ``sql`(SELECT * FROM ${table2}) as ${sql.identifier('t2')}` ``.
fn every_table2() -> Subquery<Table2Table<T2>> {
    sql!("(SELECT * FROM {})", table2).as_table(table2.alias::<T2>())
}

// drizzle-orm/type-tests/pg/select.ts:1327
#[test]
fn left_join_lateral_of_a_sql() {
    let sq_id = sql!(Option<i32>, "{}.{}", identifier("t2"), identifier("id"));
    let query = select((table1, sq_id.as_("sqId")))
        .from(table1)
        .left_join_lateral(every_table2(), sql!("true"));

    assert_row::<(Table1, Option<i32>), _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        r#"select "table1"."id", "table1"."name", "t2"."id" as "sqId" from "table1" left join lateral (SELECT * FROM "table2") "t2" on true"#
    );
}

// drizzle-orm/type-tests/pg/select.ts:1388 and :1449
#[test]
fn inner_and_cross_join_lateral_of_a_sql() {
    let start = || {
        let sq_id = sql!(i32, "{}.{}", identifier("t2"), identifier("id"));
        select((table1, sq_id.as_("sqId"))).from(table1)
    };
    let inner = start().inner_join_lateral(every_table2(), sql!("true"));
    let cross = start().cross_join_lateral(every_table2());

    assert_row::<(Table1, i32), _, _, _>(&inner);
    assert_row::<(Table1, i32), _, _, _>(&cross);
    let (sql, _) = inner.to_sql();
    assert!(
        sql.ends_with(r#" inner join lateral (SELECT * FROM "table2") "t2" on true"#),
        "{sql}"
    );
    let (sql, _) = cross.to_sql();
    assert!(
        sql.ends_with(r#" cross join lateral (SELECT * FROM "table2") "t2""#),
        "{sql}"
    );
}

// What Drizzle does not have: the columns are typed like those of a table.
#[test]
fn the_columns_of_a_sql_are_typed() {
    let t2 = table2.alias::<T2>();

    let whole = select(())
        .from(table1)
        .left_join(every_table2(), eq(t2.table1_id, table1.id));
    assert_row::<(Table1, Option<Table2>), _, _, _>(&whole);

    let listed = select((table1.id, t2.age))
        .from(table1)
        .left_join(every_table2(), eq(t2.table1_id, table1.id));
    assert_row::<(i32, Option<i32>), _, _, _>(&listed);
    assert_eq!(
        listed.to_sql().0,
        r#"select "table1"."id", "t2"."age" from "table1" left join (SELECT * FROM "table2") "t2" on "t2"."table1_id" = "table1"."id""#
    );
}

#[test]
fn a_function_in_from_takes_parameters() {
    let query = select((number.number,))
        .from(sql!("generate_series({}, {})", 1, 3).as_table(number))
        .where_(gt(number.number, 2));

    let (sql, params) = query.to_sql();
    assert_eq!(
        sql,
        r#"select "number"."number" from generate_series($1, $2) "number" where "number"."number" > $3"#
    );
    assert_eq!(params, [Value::I32(1), Value::I32(3), Value::I32(2)]);

    let whole = select(()).from(sql!("generate_series(1, 3)").as_table(number));
    assert_row::<Number, _, _, _>(&whole);
    assert_eq!(
        whole.to_sql().0,
        r#"select "number"."number" from generate_series(1, 3) "number""#
    );
}

// A `sql!` after `lateral` uses the columns of the tables before it.
#[test]
fn a_lateral_sql_uses_an_earlier_table() {
    let (sql, _) = select((table1.id, number.number))
        .from(table1)
        .cross_join_lateral(sql!("generate_series(1, {})", table1.id).as_table(number))
        .to_sql();

    assert_eq!(
        sql,
        r#"select "table1"."id", "number"."number" from "table1" cross join lateral generate_series(1, "table1"."id") "number""#
    );
}

// drizzle-orm/type-tests/pg/update.ts:97 and :98. There the condition of the
// join gets no columns for the `sql` in `from`. Here it has those of `number`.
#[test]
fn update_from_a_sql_joined_to_a_sql() {
    let (sql, params) = update(users)
        .from(sql!("generate_series(1, {})", 9).as_table(number))
        .left_join(
            sql!("(select id from {})", cities).as_table(cities_sq),
            eq(cities_sq.id, number.number),
        )
        .set(users.home_city, 5)
        .where_(eq(users.id, number.number))
        .to_sql();

    assert_eq!(
        sql,
        r#"update "users_table" set "home_city" = $1 from generate_series(1, $2) "number" left join (select id from "cities_table") "cities_sq" on "cities_sq"."id" = "number"."number" where "users_table"."id" = "number"."number""#
    );
    assert_eq!(params, [Value::I32(5), Value::I32(9)]);
}

// drizzle-orm/type-tests/pg/update.ts:107 and :108
#[test]
fn update_from_a_table_joined_to_a_sql() {
    let (sql, _) = update(users)
        .from(cities)
        .left_join(
            sql!("generate_series(1, 9)").as_table(number),
            eq(number.number, cities.id),
        )
        .set(users.home_city, cities.id)
        .to_sql();

    assert_eq!(
        sql,
        r#"update "users_table" set "home_city" = "cities_table"."id" from "cities_table" left join generate_series(1, 9) "number" on "number"."number" = "cities_table"."id""#
    );
}

// drizzle-orm/type-tests/pg/update.ts:120 and :121
#[test]
fn update_from_a_cte_joined_to_a_sql() {
    let city_ids = select((cities.id,)).from(cities).as_cte(cities_sq);
    let (sql, _) = with([city_ids])
        .update(users)
        .from(cte(cities_sq))
        .left_join(
            sql!("generate_series(1, 9)").as_table(number),
            eq(number.number, cities_sq.id),
        )
        .set(users.home_city, cities_sq.id)
        .to_sql();

    assert_eq!(
        sql,
        r#"with "cities_sq" as (select "id" from "cities_table") update "users_table" set "home_city" = "cities_sq"."id" from "cities_sq" left join generate_series(1, 9) "number" on "number"."number" = "cities_sq"."id""#
    );
}
