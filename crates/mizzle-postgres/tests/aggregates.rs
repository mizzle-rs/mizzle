//! Aggregates, `group by` and `db.count(table)`, run on Postgres: every sum
//! and average decodes into the type that `Summable` names, and nothing to
//! aggregate is `None`. Setup and isolation are described in `common/mod.rs`.

mod common;

use common::connect;
use jiff::{Span, ToSpan};
use mizzle::prelude::*;
use mizzle::type_rules::Summable;
use mizzle::{Interval, Numeric};

/// A type of the caller's own that opts in to `sum` and `avg`.
#[derive(Debug, Clone, PartialEq, IntoValue, FromValue)]
struct Cents(i64);

impl Summable for Cents {
    type Sum = Numeric;
    type Average = Numeric;
}

#[derive(Table)]
#[table(name = "numbers")]
struct Numbers {
    small: i16,
    int: i32,
    big: i64,
    real: f32,
    double: f64,
    exact: Numeric,
    length: Interval,
    span: Span,
    cents: Cents,
}

const EMPTY_NUMBERS: &str = "
    create temporary table numbers (
        small smallint not null,
        int integer not null,
        big bigint not null,
        real real not null,
        double double precision not null,
        exact numeric not null,
        length interval not null,
        span interval not null,
        cents bigint not null
    );
";

const TWO_ROWS: &str = "
    insert into numbers values
        (1, 1, 1, 1.5, 1.5, 1.5, '1 day', '1 hour', 1),
        (2, 2, 2, 3.5, 3.5, 3.5, '3 days', '3 hours', 2);
";

#[derive(Debug, PartialEq, Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
    city_id: Option<i32>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "cities")]
struct City {
    id: i32,
    name: String,
}

/// John and Jane live in Paris, Jack has no city, and nobody lives in London.
const USERS_AND_CITIES: &str = "
    create temporary table cities (id integer primary key, name text not null);
    create temporary table users (id integer primary key, name text not null, city_id integer);
    insert into cities values (1, 'Paris'), (2, 'London');
    insert into users values (1, 'John', 1), (2, 'Jane', 1), (3, 'Jack', null);
";

#[expect(clippy::unwrap_used, reason = "test data fails the test loudly")]
fn numeric(value: &str) -> Option<Numeric> {
    Some(value.parse().unwrap())
}

fn days(days: i32) -> Option<Interval> {
    Some(Interval {
        days,
        ..Interval::default()
    })
}

#[tokio::test]
async fn sum_decodes_for_every_summable_type() {
    let db = connect(&[EMPTY_NUMBERS, TWO_ROWS].concat()).await;

    let (small, int, big, real, double, exact, length, span, cents) = db
        .select((
            sum(numbers.small),
            sum(numbers.int),
            sum(numbers.big),
            sum(numbers.real),
            sum(numbers.double),
            sum(numbers.exact),
            sum(numbers.length),
            sum(numbers.span),
            sum(numbers.cents),
        ))
        .from(numbers)
        .one()
        .await
        .unwrap();

    assert_eq!((small, int, big), (Some(3), Some(3), numeric("3")));
    assert_eq!(
        (real, double, exact),
        (Some(5.0), Some(5.0), numeric("5.0"))
    );
    assert_eq!((length, cents), (days(4), numeric("3")));
    assert_eq!(span.unwrap().fieldwise(), 4.hours().fieldwise());
}

#[tokio::test]
async fn avg_decodes_for_every_summable_type() {
    let db = connect(&[EMPTY_NUMBERS, TWO_ROWS].concat()).await;

    let (small, int, big, real, double, exact, length, span, cents) = db
        .select((
            avg(numbers.small),
            avg(numbers.int),
            avg(numbers.big),
            avg(numbers.real),
            avg(numbers.double),
            avg(numbers.exact),
            avg(numbers.length),
            avg(numbers.span),
            avg(numbers.cents),
        ))
        .from(numbers)
        .one()
        .await
        .unwrap();

    let one_and_a_half = numeric("1.5000000000000000");
    assert_eq!(small, one_and_a_half);
    assert_eq!(int, one_and_a_half);
    assert_eq!(big, one_and_a_half);
    assert_eq!(cents, one_and_a_half);
    assert_eq!((real, double), (Some(2.5), Some(2.5)));
    assert_eq!(exact, numeric("2.5000000000000000"));
    assert_eq!(length, days(2));
    assert_eq!(span.unwrap().fieldwise(), 2.hours().fieldwise());
}

#[tokio::test]
async fn aggregates_of_no_rows_are_none_and_counts_are_zero() {
    let db = connect(EMPTY_NUMBERS).await;

    let row = db
        .select((
            count(),
            count_non_null(numbers.int),
            sum(numbers.int),
            avg(numbers.int),
            min(numbers.int),
            max(numbers.cents),
        ))
        .from(numbers)
        .one()
        .await
        .unwrap();

    assert_eq!(row, (0, 0, None, None, None, None));
    assert_eq!(db.count(numbers).await.unwrap(), 0);
}

#[tokio::test]
async fn count_non_null_of_a_left_joined_column_is_zero_without_a_match() {
    let db = connect(USERS_AND_CITIES).await;

    let rows = db
        .select((cities.name, count(), count_non_null(users.id)))
        .from(cities)
        .left_join(users, eq(users.city_id, cities.id))
        .group_by(cities.id)
        .order_by(cities.id)
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [("Paris".to_owned(), 2, 2), ("London".to_owned(), 1, 0)]
    );
}

#[tokio::test]
async fn having_filters_groups_and_order_by_sorts_them_by_an_aggregate() {
    let db = connect(USERS_AND_CITIES).await;

    let rows = db
        .select((users.city_id, max(users.name)))
        .from(users)
        .group_by(users.city_id)
        .having(gte(sum(users.id), Some(3)))
        .order_by((desc(count()), users.city_id))
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [
            (Some(1), Some("John".to_owned())),
            (None, Some("Jack".to_owned())),
        ]
    );
}

#[tokio::test]
async fn an_empty_expression_counts_and_compares_as_null() {
    let db = connect(USERS_AND_CITIES).await;

    let row = db
        .select((count_non_null(and([])),))
        .from(users)
        .where_(is_null(and([])))
        .one()
        .await
        .unwrap();

    assert_eq!(row, (0,));
}

#[tokio::test]
async fn a_second_where_on_a_table_count_joins_the_first_with_and() {
    let db = connect(USERS_AND_CITIES).await;

    let query = db
        .count(users)
        .where_(is_not_null(users.city_id))
        .where_(and([]))
        .where_(gt(users.id, 1));

    assert_eq!(
        query.to_sql(),
        (
            r#"select count(*) from "users" where ((("users"."city_id" is not null)) and ("users"."id" > $1))"#
                .to_owned(),
            vec![Value::I32(1)]
        )
    );
    assert_eq!(query.await.unwrap(), 1);
}

#[tokio::test]
async fn a_table_count_in_a_transaction_sees_its_rows() {
    let db = connect(USERS_AND_CITIES).await;
    let tx = db.begin().await.unwrap();

    tx.delete(users).where_(eq(users.id, 1)).await.unwrap();
    assert_eq!(tx.count(users).await.unwrap(), 2);
    drop(tx);

    assert_eq!(db.count(users).await.unwrap(), 3);
}

// drizzle-orm/type-tests/pg/count.ts:35 and :37
#[tokio::test]
async fn a_table_count_is_an_i64() {
    let db = connect(USERS_AND_CITIES).await;

    let separate: i64 = db.count(users).await.unwrap();
    let separate_filters: i64 = db
        .count(users)
        .where_(and([gt(users.id, 1), ne(users.name, "forbidden")]))
        .await
        .unwrap();

    assert_eq!((separate, separate_filters), (3, 2));
}
