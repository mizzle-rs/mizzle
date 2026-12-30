//! Every kind of condition as an operand of every operator: Postgres must read
//! them in the order in which the Rust calls nest (decision #177).
//!
//! Each condition stands beside its value for a row, computed in Rust. The test
//! compares the two for every row, so an operator that needs parentheses and has
//! none shows up here, also when Postgres accepts the query. Setup and isolation
//! are described in `common/mod.rs`.

mod common;

use common::connect;
use mizzle::Correlated;
use mizzle::prelude::*;

#[derive(Debug, Clone, Table)]
#[table(name = "samples")]
struct Sample {
    id: i32,
    first: bool,
    second: bool,
    maybe: Option<bool>,
    number: i32,
    name: String,
    tags: Vec<String>,
}

/// One row with the number 1, so a subquery finds the samples with this number.
#[derive(Debug, Clone, Table)]
#[table(name = "ones")]
struct One {
    number: i32,
}

/// A `boolean` of SQL, where `None` is `NULL`.
type SqlBool = Option<bool>;

/// A condition, and its value for each sample.
struct Case {
    /// The Rust call, for the message of a failure.
    call: String,
    condition: Condition<SampleTable>,
    values: Vec<SqlBool>,
}

/// Every combination of the values that the conditions look at.
fn every_sample() -> Vec<Sample> {
    let mut rows = Vec::new();
    let mut id = 0;
    for first in [true, false] {
        for second in [true, false] {
            for maybe in [Some(true), Some(false), None] {
                for number in 0..4 {
                    for name in ["abc", "xyz"] {
                        id += 1;
                        rows.push(Sample {
                            id,
                            first,
                            second,
                            maybe,
                            number,
                            name: name.to_owned(),
                            tags: vec![name.to_owned()],
                        });
                    }
                }
            }
        }
    }
    rows
}

fn sql_not(value: SqlBool) -> SqlBool {
    value.map(|value| !value)
}

fn sql_and(left: SqlBool, right: SqlBool) -> SqlBool {
    match (left, right) {
        (Some(false), _) | (_, Some(false)) => Some(false),
        (Some(true), Some(true)) => Some(true),
        _ => None,
    }
}

fn sql_or(left: SqlBool, right: SqlBool) -> SqlBool {
    sql_not(sql_and(sql_not(left), sql_not(right)))
}

fn number_is_one() -> Select<Correlated<OneTable, SampleTable>, (), (Column<OneTable, i32>,)> {
    select((ones.number,))
        .from(ones)
        .correlated_with(samples)
        .where_(eq(ones.number, samples.number))
}

/// The conditions to nest.
fn conditions(rows: &[Sample]) -> Vec<Case> {
    let case = |call: &str, condition, value: fn(&Sample) -> SqlBool| Case {
        call: call.to_owned(),
        condition,
        values: rows.iter().map(value).collect(),
    };
    let maybe_is_first = || eq(samples.maybe, samples.first);
    let above_one = || gt(samples.number, 1);
    let no_numbers = Vec::<i32>::new;

    vec![
        case(
            "eq(first, second)",
            eq(samples.first, samples.second),
            |row| Some(row.first == row.second),
        ),
        case("eq(maybe, first)", maybe_is_first(), |row| {
            row.maybe.map(|maybe| maybe == row.first)
        }),
        case("gt(number, 1)", above_one(), |row| Some(row.number > 1)),
        case("is_null(maybe)", is_null(samples.maybe), |row| {
            Some(row.maybe.is_none())
        }),
        case(
            "in_array(number, [1, 2])",
            in_array(samples.number, [1, 2]),
            |row| Some([1, 2].contains(&row.number)),
        ),
        case(
            "in_array(number, [])",
            in_array(samples.number, no_numbers()),
            |_| Some(false),
        ),
        case(
            "not_in_array(number, [])",
            not_in_array(samples.number, no_numbers()),
            |_| Some(true),
        ),
        case(
            "not_in_array(number, [1])",
            not_in_array(samples.number, [1]),
            |row| Some(row.number != 1),
        ),
        case(
            "between(number, 1, 2)",
            between(samples.number, 1, 2),
            |row| Some((1..=2).contains(&row.number)),
        ),
        case(
            "not_between(number, 1, 2)",
            not_between(samples.number, 1, 2),
            |row| Some(!(1..=2).contains(&row.number)),
        ),
        case("like(name, 'a%')", like(samples.name, "a%"), |row| {
            Some(row.name.starts_with('a'))
        }),
        case(
            "not_like(name, 'a%')",
            not_like(samples.name, "a%"),
            |row| Some(!row.name.starts_with('a')),
        ),
        case(
            "array_contains(tags, ['abc'])",
            array_contains(samples.tags, ["abc"]),
            |row| Some(row.tags.contains(&"abc".to_owned())),
        ),
        case(
            "and([maybe = first, number > 1])",
            and([maybe_is_first(), above_one()]),
            |row| {
                sql_and(
                    row.maybe.map(|maybe| maybe == row.first),
                    Some(row.number > 1),
                )
            },
        ),
        case(
            "or([maybe = first, number > 1])",
            or([maybe_is_first(), above_one()]),
            |row| {
                sql_or(
                    row.maybe.map(|maybe| maybe == row.first),
                    Some(row.number > 1),
                )
            },
        ),
        case("not(first)", not(samples.first), |row| Some(!row.first)),
        case("not(eq(maybe, first))", not(maybe_is_first()), |row| {
            row.maybe.map(|maybe| maybe != row.first)
        }),
        case("exists(..)", exists(number_is_one()), |row| {
            Some(row.number == 1)
        }),
        case("not_exists(..)", not_exists(number_is_one()), |row| {
            Some(row.number != 1)
        }),
        case(
            "eq(first, is_null(maybe))",
            eq(samples.first, is_null(samples.maybe)),
            |row| Some(row.first == row.maybe.is_none()),
        ),
        case(
            "eq(first, in_array(number, [1, 2]))",
            eq(samples.first, in_array(samples.number, [1, 2])),
            |row| Some(row.first == [1, 2].contains(&row.number)),
        ),
        case(
            "eq(maybe, not(first))",
            eq(samples.maybe, not(samples.first)),
            |row| row.maybe.map(|maybe| maybe != row.first),
        ),
        case(
            "eq(maybe, not_exists(..))",
            eq(samples.maybe, not_exists(number_is_one())),
            |row| row.maybe.map(|maybe| maybe == (row.number != 1)),
        ),
    ]
}

/// `inner` as each operand of each operator.
fn with_operators(inner: &Case, rows: &[Sample]) -> Vec<Case> {
    let case = |call: &str, condition, value: fn(SqlBool, &Sample) -> SqlBool| Case {
        call: call.replace("{}", &inner.call),
        condition,
        values: inner
            .values
            .iter()
            .zip(rows)
            .map(|(inner, row)| value(*inner, row))
            .collect(),
    };
    let condition = || inner.condition.clone();
    let second = samples.second;

    vec![
        case("not({})", not(condition()), |inner, _| sql_not(inner)),
        case("is_null({})", is_null(condition()), |inner, _| {
            Some(inner.is_none())
        }),
        case("is_not_null({})", is_not_null(condition()), |inner, _| {
            Some(inner.is_some())
        }),
        case("eq({}, second)", eq(condition(), second), |inner, row| {
            Some(inner? == row.second)
        }),
        case("eq({}, false)", eq(condition(), false), |inner, _| {
            sql_not(inner)
        }),
        case("ne({}, true)", ne(condition(), true), |inner, _| {
            sql_not(inner)
        }),
        case("lt({}, true)", lt(condition(), true), |inner, _| {
            sql_not(inner)
        }),
        case("gte({}, second)", gte(condition(), second), |inner, row| {
            Some(inner? >= row.second)
        }),
        case("eq(second, {})", eq(second, condition()), |inner, row| {
            Some(row.second == inner?)
        }),
        case("lt(second, {})", lt(second, condition()), |inner, row| {
            Some(!row.second & inner?)
        }),
        case(
            "in_array({}, [true, false])",
            in_array(condition(), [true, false]),
            |inner, _| inner.map(|_| true),
        ),
        case(
            "in_array({}, [false])",
            in_array(condition(), [false]),
            |inner, _| sql_not(inner),
        ),
        case(
            "not_in_array({}, [true])",
            not_in_array(condition(), [true]),
            |inner, _| sql_not(inner),
        ),
        case(
            "in_array(second, [{}])",
            in_array(second, [condition()]),
            |inner, row| Some(row.second == inner?),
        ),
        case(
            "between({}, false, second)",
            between(condition(), false, second),
            |inner, row| Some(inner? <= row.second),
        ),
        case(
            "between({}, false, true)",
            between(condition(), false, true),
            |inner, _| inner.map(|_| true),
        ),
        case(
            "between(second, {}, true)",
            between(second, condition(), true),
            |inner, row| Some(inner? <= row.second),
        ),
        case(
            "between(second, false, {})",
            between(second, false, condition()),
            |inner, row| Some(row.second <= inner?),
        ),
        case(
            "and([first, {}])",
            and([eq(samples.first, true), condition()]),
            |inner, row| sql_and(Some(row.first), inner),
        ),
        case(
            "or([first, {}])",
            or([eq(samples.first, true), condition()]),
            |inner, row| sql_or(Some(row.first), inner),
        ),
    ]
}

#[tokio::test]
async fn a_condition_keeps_its_meaning_as_an_operand() {
    let db = connect(
        "create temporary table samples (
            id integer not null,
            first boolean not null,
            second boolean not null,
            maybe boolean,
            number integer not null,
            name text not null,
            tags text[] not null
         );
         create temporary table ones (number integer not null);
         insert into ones values (1);",
    )
    .await;
    let rows = every_sample();
    db.insert(samples).values(&rows).await.unwrap();

    let mut cases = conditions(&rows);
    let nested: Vec<Case> = cases
        .iter()
        .flat_map(|inner| with_operators(inner, &rows))
        .collect();
    cases.extend(nested);

    let mut failures = Vec::new();
    for case in cases {
        let value = sql!(Option<bool>, "{}", case.condition.clone());
        let query = db.select((value,)).from(samples).order_by(samples.id);
        let result = query.clone().all().await;
        let expected: Vec<(SqlBool,)> = case.values.into_iter().map(|value| (value,)).collect();
        match result {
            Ok(values) if values == expected => {}
            Ok(_) => failures.push(format!("{}: wrong values, {}", case.call, query.to_sql().0)),
            Err(error) => failures.push(format!("{}: {error}", case.call)),
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
