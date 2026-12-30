//! SQL text of `inline_params`, which writes the values of an expression into
//! the SQL as literals. `mizzle-postgres/tests/inline_params.rs` checks
//! that Postgres reads each literal as the same value.

use mizzle::prelude::*;
use mizzle::{Interval, Numeric, TimeTz};

#[derive(Debug, Clone, Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
}

/// A value that is already a [`Value`], such as a time without jiff.
struct Raw(Value);

impl IntoValue for Raw {
    fn into_value(self) -> Value {
        self.0
    }
}

/// The literal of `value`. It must leave no parameter behind.
fn literal(value: impl IntoValue) -> String {
    let (sql, params) = sql!("{}", value).inline_params().to_sql();
    assert_eq!(params, []);
    sql
}

#[test]
fn numbers_booleans_and_null_are_bare() {
    assert_eq!(literal(3_i16), "3");
    assert_eq!(literal(3_i32), "3");
    assert_eq!(literal(i64::MAX), "9223372036854775807");
    assert_eq!(literal(true), "true");
    assert_eq!(literal(false), "false");
    assert_eq!(literal(None::<i32>), "null");
}

#[test]
fn a_negative_number_does_not_join_a_minus_before_it() {
    // `--5` would start a comment.
    let (sql, _) = sql!("select 1 -{}", -5).inline_params().to_sql();
    assert_eq!(sql, "select 1 -'-5'::integer");
    assert_eq!(literal(i16::MIN), "'-32768'::smallint");
    assert_eq!(literal(i64::MIN), "'-9223372036854775808'::bigint");
}

#[test]
fn other_numbers_name_their_type() {
    // A bare `0.1` is a `numeric`, which no `real` equals, and a bare `1` is an
    // `integer`, which divides without a fraction.
    let numeric: Numeric = "1".parse().unwrap();
    assert_eq!(literal(numeric), "'1'::numeric");
    assert_eq!(literal(0.1_f32), "'0.1'::real");
    assert_eq!(literal(5.0_f64), "'5'::double precision");
    assert_eq!(literal(f64::NAN), "'NaN'::double precision");
    assert_eq!(literal(f64::NEG_INFINITY), "'-inf'::double precision");
}

#[test]
fn a_text_cannot_leave_its_quotes() {
    assert_eq!(literal("John"), "'John'");
    assert_eq!(literal(""), "''");
    assert_eq!(literal("O'Brien"), "'O''Brien'");
    assert_eq!(
        literal("'; drop table users; --"),
        "'''; drop table users; --'"
    );
    // Without the `E`, a backslash means something else when
    // `standard_conforming_strings` is off: `\'` would be a quote in the text.
    assert_eq!(literal(r"\'; --"), r" E'\\''; --'");
    assert_eq!(literal("$1"), "'$1'");
}

#[test]
fn json_uuid_and_bytea_are_quoted() {
    let json = Raw(Value::Json(r#"{"name":"O'Brien"}"#.to_owned()));
    assert_eq!(literal(json), r#"'{"name":"O''Brien"}'"#);

    let bytes = [
        0xa0, 0xee, 0xbc, 0x99, 0x9c, 0x0b, 0x4e, 0xf8, 0xbb, 0x6d, 0x6b, 0xb9, 0xbd, 0x38, 0x0a,
        0x01,
    ];
    assert_eq!(
        literal(Raw(Value::Uuid(bytes))),
        "'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a01'::uuid"
    );
    assert_eq!(literal(vec![0_u8, 0x5c, 0xff]), r" E'\\x005cff'::bytea");
}

const DAY_MICROS: i64 = 86_400_000_000;

#[test]
fn time_values_are_iso_text() {
    let date = |days| literal(Raw(Value::Date(days)));
    assert_eq!(date(0), "'2000-01-01'::date");
    assert_eq!(date(59), "'2000-02-29'::date");
    assert_eq!(date(-1), "'1999-12-31'::date");
    assert_eq!(date(-730_119), "'0001-01-01'::date");
    assert_eq!(date(-730_120), "'0001-12-31 BC'::date");
    assert_eq!(date(2_921_940), "'10000-01-01'::date");
    assert_eq!(date(i32::MAX), "'infinity'::date");
    assert_eq!(date(i32::MIN), "'-infinity'::date");

    let timestamp = |micros| literal(Raw(Value::Timestamp(micros)));
    assert_eq!(timestamp(0), "'2000-01-01 00:00:00'::timestamp");
    assert_eq!(timestamp(-1), "'1999-12-31 23:59:59.999999'::timestamp");
    assert_eq!(timestamp(i64::MAX), "'infinity'::timestamp");

    let timestamptz = |micros| literal(Raw(Value::TimestampTz(micros)));
    assert_eq!(
        timestamptz(DAY_MICROS + 1),
        "'2000-01-02 00:00:00.000001+00'::timestamptz"
    );
    assert_eq!(
        timestamptz(-730_120 * DAY_MICROS),
        "'0001-12-31 00:00:00+00 BC'::timestamptz"
    );
    assert_eq!(timestamptz(i64::MIN), "'-infinity'::timestamptz");

    let time = |micros| literal(Raw(Value::Time(micros)));
    assert_eq!(time(3_723_000_004), "'01:02:03.000004'::time");
    assert_eq!(time(DAY_MICROS), "'24:00:00'::time");
}

#[test]
fn a_negative_time_keeps_its_sign() {
    // Postgres refuses it, as it refuses the parameter.
    assert_eq!(literal(Raw(Value::Time(-1))), "'-00:00:00.000001'::time");
    let time = TimeTz {
        microseconds: -1_000_000,
        offset_seconds: 3_600,
    };
    assert_eq!(literal(time), "'-00:00:01+01:00:00'::timetz");
}

#[test]
fn an_interval_gives_each_part_its_sign() {
    let interval = Interval {
        months: 14,
        days: -3,
        microseconds: -14_706_000_000,
    };
    assert_eq!(literal(interval), "'+14 mons -3 days -04:05:06'::interval");

    let infinity = Interval {
        months: i32::MAX,
        days: i32::MAX,
        microseconds: i64::MAX,
    };
    assert_eq!(literal(infinity), "'infinity'::interval");
}

#[test]
fn an_array_quotes_the_elements_that_need_it() {
    assert_eq!(literal(vec!["a", "b"]), "'{a,b}'");
    assert_eq!(literal(vec![1, -2]), "'{1,-2}'");
    assert_eq!(literal(vec![Some(true), None]), "'{t,NULL}'");
    assert_eq!(literal(vec!["NULL", ""]), r#"'{"NULL",""}'"#);
    assert_eq!(literal(vec!["a,b", "{c}", " d"]), r#"'{"a,b","{c}"," d"}'"#);
    assert_eq!(literal(vec!["it's"]), "'{it''s}'");
    // Escaped for the array, then for the string.
    assert_eq!(literal(vec![r#"""#]), r#" E'{"\\""}'"#);
    assert_eq!(literal(vec![r"\"]), r#" E'{"\\\\"}'"#);
    assert_eq!(literal(vec![vec![1, 2], vec![3, 4]]), "'{{1,2},{3,4}}'");
    assert_eq!(literal(Vec::<i32>::new()), "'{}'");
    assert_eq!(literal(vec![Vec::<i32>::new()]), "'{}'");
}

#[test]
fn only_the_values_of_the_expression_are_inlined() {
    let filter = and([
        eq(users.name, "John").inline_params(),
        gt(users.id, 1),
        lt(users.id, 9).inline_params(),
    ]);
    let (sql, params) = select(()).from(users).where_(filter).limit(5).to_sql();
    assert_eq!(
        sql,
        r#"select "id", "name" from "users" where (("users"."name" = 'John') and ("users"."id" > $1) and ("users"."id" < 9)) limit $2"#
    );
    assert_eq!(params, [Value::I32(1), Value::I64(5)]);
}

#[test]
fn a_nested_expression_and_a_subquery_are_inlined_too() {
    let johns = select((users.id,))
        .from(users)
        .where_(eq(users.name, "John"))
        .limit(5);
    let filter = and([
        sql!("{} > {}", users.id, sql!(i32, "abs({})", 3)),
        in_array(users.id, johns),
    ]);
    // The value after the inlined expression is a parameter again.
    let filter = and([filter.inline_params(), ne(users.id, 7)]);
    let (sql, params) = select(()).from(users).where_(filter).to_sql();
    assert_eq!(
        sql,
        r#"select "id", "name" from "users" where (((("users"."id" > abs(3)) and ("users"."id" in (select "users"."id" from "users" where "users"."name" = 'John' limit 5)))) and ("users"."id" <> $1))"#
    );
    assert_eq!(params, [Value::I32(7)]);
}

#[test]
fn an_empty_condition_stays_empty() {
    let nothing: Condition<UserTable> = and([]).inline_params();
    let (sql, _) = select(()).from(users).where_(nothing).to_sql();
    assert_eq!(sql, r#"select "id", "name" from "users""#);
}
