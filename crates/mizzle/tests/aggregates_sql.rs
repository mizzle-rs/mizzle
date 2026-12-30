//! Aggregates, `group by` and `having`: the SQL text, rendered with
//! `to_sql()` and no database, and the type each aggregate reads as.
//!
//! Expected SQL follows Drizzle's `sql/functions/aggregate.ts` and the clause
//! order of `drizzle-orm/src/pg-core/dialect.ts:567`.

mod row_type;

use mizzle::prelude::*;
use row_type::assert_row;

#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod tables {
    use mizzle::{Interval, Numeric, Table};

    #[derive(Table)]
    #[table(name = "users")]
    pub struct User {
        id: i32,
        name: String,
        city_id: Option<i32>,
    }

    #[derive(Table)]
    #[table(name = "posts")]
    pub struct Post {
        id: i32,
        author_id: i32,
    }

    #[derive(Table)]
    #[table(name = "numbers")]
    pub struct Numbers {
        small: i16,
        int: i32,
        big: i64,
        real: f32,
        double: f64,
        exact: Numeric,
        length: Interval,
        optional: Option<i32>,
    }
}

use mizzle::{Interval, Numeric};
use tables::{numbers, posts, users};

#[test]
fn count_renders_as_in_drizzle() {
    let query = select((
        count(),
        count_non_null(users.city_id),
        count_distinct(users.name),
    ))
    .from(users);
    assert_row::<(i64, i64, i64), _, _, _>(&query);

    assert_eq!(
        query.to_sql().0,
        r#"select count(*), count("city_id"), count(distinct "name") from "users""#
    );
}

#[test]
fn sum_and_average_render_as_in_drizzle() {
    let query = select((
        sum(numbers.int),
        sum_distinct(numbers.int),
        avg(numbers.int),
        avg_distinct(numbers.int),
    ))
    .from(numbers);

    assert_eq!(
        query.to_sql().0,
        r#"select sum("int"), sum(distinct "int"), avg("int"), avg(distinct "int") from "numbers""#
    );
}

#[test]
fn sum_reads_as_the_type_postgres_returns() {
    let query = select((
        sum(numbers.small),
        sum(numbers.int),
        sum(numbers.big),
        sum(numbers.real),
        sum(numbers.double),
        sum(numbers.exact),
        sum(numbers.length),
        sum(numbers.optional),
    ))
    .from(numbers);
    assert_row::<
        (
            Option<i64>,
            Option<i64>,
            Option<Numeric>,
            Option<f32>,
            Option<f64>,
            Option<Numeric>,
            Option<Interval>,
            Option<i64>,
        ),
        _,
        _,
        _,
    >(&query);
}

#[test]
fn average_reads_as_the_type_postgres_returns() {
    let query = select((
        avg(numbers.small),
        avg(numbers.int),
        avg(numbers.big),
        avg(numbers.real),
        avg(numbers.double),
        avg(numbers.exact),
        avg(numbers.length),
        avg(numbers.optional),
    ))
    .from(numbers);
    assert_row::<
        (
            Option<Numeric>,
            Option<Numeric>,
            Option<Numeric>,
            Option<f64>,
            Option<f64>,
            Option<Numeric>,
            Option<Interval>,
            Option<Numeric>,
        ),
        _,
        _,
        _,
    >(&query);
}

#[test]
fn min_and_max_read_as_an_option_of_the_column() {
    let query = select((min(users.name), max(users.city_id))).from(users);
    assert_row::<(Option<String>, Option<i32>), _, _, _>(&query);

    assert_eq!(
        query.to_sql().0,
        r#"select min("name"), max("city_id") from "users""#
    );
}

#[test]
fn an_aggregate_takes_an_expression() {
    let query = select((max(sql!(i32, "length({})", users.name)),)).from(users);
    assert_row::<(Option<i32>,), _, _, _>(&query);

    assert_eq!(
        query.to_sql().0,
        r#"select max(length("name")) from "users""#
    );
}

#[test]
fn an_aggregate_is_an_argument_of_sql() {
    let query = select((sql!(i64, "coalesce({}, 0)::bigint", sum(numbers.big)),)).from(numbers);

    assert_eq!(
        query.to_sql().0,
        r#"select coalesce(sum("big"), 0)::bigint from "numbers""#
    );
}

#[test]
fn an_aggregate_is_a_sort_key() {
    let query = select((users.city_id,))
        .from(users)
        .group_by(users.city_id)
        .order_by((desc(count()), users.city_id));

    assert_eq!(
        query.to_sql().0,
        r#"select "city_id" from "users" group by "users"."city_id" order by count(*) desc, "users"."city_id""#
    );
}

#[test]
fn group_by_takes_several_columns_and_expressions() {
    let (sql, params) = select((users.name, count()))
        .from(users)
        .group_by((users.id, sql!(i32, "{} % {}", users.id, 2), users.name))
        .to_sql();

    assert_eq!(
        sql,
        r#"select "name", count(*) from "users" group by "users"."id", "users"."id" % $1, "users"."name""#
    );
    assert_eq!(params, [Value::I32(2)]);
}

#[test]
fn a_second_group_by_replaces_the_first() {
    let query = select((count(),))
        .from(users)
        .group_by(users.id)
        .group_by(users.name);

    assert_eq!(
        query.to_sql().0,
        r#"select count(*) from "users" group by "users"."name""#
    );
}

#[test]
fn an_empty_expression_adds_no_group_key() {
    let nothing: Condition<_> = and([]);
    let query = select((count(),))
        .from(users)
        .group_by((nothing.clone(), users.name));
    assert_eq!(
        query.to_sql().0,
        r#"select count(*) from "users" group by "users"."name""#
    );

    let query = select((count(),)).from(users).group_by(nothing);
    assert_eq!(query.to_sql().0, r#"select count(*) from "users""#);
}

#[test]
fn a_second_having_joins_the_first_with_and() {
    let (sql, params) = select((users.name,))
        .from(users)
        .group_by(users.name)
        .having(gt(count(), 1))
        .having(lt(count(), 9))
        .to_sql();

    assert_eq!(
        sql,
        r#"select "name" from "users" group by "users"."name" having ((count(*) > $1) and (count(*) < $2))"#
    );
    assert_eq!(params, [Value::I64(1), Value::I64(9)]);
}

#[test]
fn an_empty_having_adds_no_clause() {
    let query = select((count(),)).from(users).having(and([]));

    assert_eq!(query.to_sql().0, r#"select count(*) from "users""#);
}

// drizzle-orm/type-tests/pg/result-parity.ts:166
#[test]
fn a_long_chain_keeps_the_result() {
    let query = select((users.id, count()))
        .from(users)
        .left_join(posts, eq(posts.author_id, users.id))
        .where_(gt(users.id, 0))
        .group_by(users.id)
        .having(gt(count(), 1))
        .order_by(users.id)
        .limit(10)
        .offset(5);
    assert_row::<(i32, i64), _, _, _>(&query);

    let (sql, params) = query.to_sql();
    assert_eq!(
        sql,
        r#"select "users"."id", count(*) from "users" left join "posts" on "posts"."author_id" = "users"."id" where "users"."id" > $1 group by "users"."id" having count(*) > $2 order by "users"."id" limit $3 offset $4"#
    );
    assert_eq!(
        params,
        [Value::I32(0), Value::I64(1), Value::I64(10), Value::I64(5)]
    );
}
