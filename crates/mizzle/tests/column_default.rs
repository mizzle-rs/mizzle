//! The default of a column, `#[column(default = ..)]`, as a migration writes
//! it. The expected texts are those of Drizzle's
//! `drizzle-kit/tests/postgres/pg-defaults.test.ts`, without the cast that
//! `create table` adds to an array. `mizzle-postgres/tests/column_default.rs`
//! checks that Postgres reads each default as the same value.

use mizzle::prelude::*;
use mizzle::{Interval, Line, Numeric, Point, TimeTz};

fn defaults<T: Table>(_table: T) -> Vec<Option<String>> {
    T::COLUMNS
        .iter()
        .map(mizzle::ColumnInfo::default_sql)
        .collect()
}

fn some(defaults: &[&str]) -> Vec<Option<String>> {
    defaults.iter().map(|sql| Some((*sql).to_owned())).collect()
}

#[expect(clippy::unwrap_used, reason = "a fixed text that parses")]
fn numeric(text: &str) -> Numeric {
    text.parse().unwrap()
}

fn texts(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|text| (*text).to_owned()).collect()
}

#[test]
fn numbers_and_booleans_are_bare() {
    #[derive(Table)]
    #[table(name = "samples")]
    struct Sample {
        #[column(default = 10)]
        int: i32,
        #[column(default = -10)]
        negative: i32,
        #[column(default = i16::MIN)]
        small: i16,
        #[column(default = -9_223_372_036_854_775_808)]
        big: i64,
        #[column(default = 1000.123)]
        single: f32,
        #[column(default = -10000.123)]
        double: f64,
        #[column(default = true)]
        flag: bool,
        #[column(default = None)]
        nothing: Option<i32>,
        #[column(default = Some(1))]
        nullable: Option<i32>,
    }

    assert_eq!(
        defaults(samples),
        some(&[
            "10",
            "-10",
            "-32768",
            "-9223372036854775808",
            "1000.123",
            "-10000.123",
            "true",
            "null",
            "1",
        ])
    );
}

#[derive(Clone, IntoValue, FromValue)]
enum OrderStatus {
    Placed,
    #[mizzle(label = "text'text")]
    Quoted,
}

#[derive(Clone, IntoValue, FromValue)]
struct OrderId(i64);

#[test]
fn every_other_value_is_a_quoted_string() {
    #[derive(Table)]
    #[table(name = "samples")]
    struct Sample {
        #[column(default = "text")]
        text: String,
        #[column(default = "text'text\"")]
        quotes: String,
        #[column(default = "")]
        empty: String,
        #[column(default = OrderStatus::Placed)]
        status: OrderStatus,
        #[column(default = Some(OrderStatus::Quoted))]
        old_status: Option<OrderStatus>,
        #[column(default = OrderId(7))]
        id: OrderId,
        #[column(default = numeric("10.123"))]
        amount: Numeric,
        #[column(default = f64::NAN)]
        not_a_number: f64,
        #[column(default = f32::NEG_INFINITY)]
        infinite: f32,
        #[column(default = Point { x: 1.0, y: 2.0 })]
        point: Point,
        #[column(default = Line { a: 1.0, b: 2.0, c: 3.0 })]
        line: Line,
        #[column(default = Interval { months: 0, days: 1, microseconds: 0 })]
        duration: Interval,
        #[column(default = TimeTz { microseconds: 500_000, offset_seconds: 0 })]
        opens: TimeTz,
    }

    assert_eq!(
        defaults(samples),
        some(&[
            "'text'",
            "'text''text\"'",
            "''",
            "'placed'",
            "'text''text'",
            "7",
            "'10.123'",
            "'NaN'",
            "'-inf'",
            "'(1,2)'",
            "'{1,2,3}'",
            "'+0 mons +1 days +00:00:00'",
            "'00:00:00.5+00:00:00'",
        ])
    );
}

// Drizzle doubles the backslash of a text (`pg-defaults.test.ts:640`), which
// stores two. For an enum it does not (`:1171`).
#[test]
fn a_backslash_stays_one_backslash() {
    #[derive(Table)]
    #[table(name = "samples")]
    struct Sample {
        #[column(default = r"ha\ppy")]
        text: String,
        #[column(default = vec![1, 2])]
        bytes: Vec<u8>,
    }

    assert_eq!(defaults(samples), some(&[r"'ha\ppy'", r"'\x0102'"]));
}

#[test]
fn an_array_is_written_as_postgres_prints_it() {
    #[derive(Table)]
    #[table(name = "samples")]
    struct Sample {
        #[column(default = vec![])]
        empty: Vec<i32>,
        #[column(default = vec![vec![]])]
        empty_row: Vec<Vec<i32>>,
        #[column(default = vec![vec![1, 2], vec![1, 2]])]
        grid: Vec<Vec<i32>>,
        #[column(default = vec![vec![true], vec![false]])]
        flags: Vec<Vec<bool>>,
        #[column(default = texts(&["#6ddf5b", ""]))]
        colors: Vec<String>,
        #[column(default = texts(&["'"]))]
        quote: Vec<String>,
        #[column(default = texts(&[r"text'\text", "a\"b"]))]
        escaped: Vec<String>,
        // Drizzle quotes none of these, so Postgres reads other values.
        #[column(default = texts(&[" a", "{b}", "null"]))]
        unsafe_bare: Vec<String>,
        #[column(default = Some(vec![Some(OrderStatus::Placed), None]))]
        history: Option<Vec<Option<OrderStatus>>>,
        #[column(default = vec![Point { x: 1.0, y: 2.0 }])]
        points: Vec<Point>,
    }

    assert_eq!(
        defaults(samples),
        some(&[
            "'{}'",
            "'{}'",
            "'{{1,2},{1,2}}'",
            "'{{t},{f}}'",
            r##"'{#6ddf5b,""}'"##,
            "'{''}'",
            r#"'{"text''\\text","a\"b"}'"#,
            r#"'{" a","{b}","null"}'"#,
            "'{placed,NULL}'",
            r#"'{"(1,2)"}'"#,
        ])
    );
}

#[test]
fn an_expression_is_written_as_it_is() {
    #[derive(Table)]
    #[table(name = "samples")]
    struct Sample {
        #[column(default = sql!("gen_random_uuid()"))]
        id: String,
        #[column(default = sql!("true"))]
        flag: Option<bool>,
        // Drizzle cuts the cast off, which stores the time too.
        #[column(default = sql!("now()::date"))]
        day: String,
        // Postgres takes no parameters here.
        #[column(default = sql!("repeat({}, {})", "it's", 2))]
        repeated: String,
    }

    assert_eq!(
        defaults(samples),
        some(&[
            "gen_random_uuid()",
            "true",
            "now()::date",
            "repeat('it''s', 2)",
        ])
    );
}

#[test]
#[expect(dead_code, reason = "only the columns are used, rows are never read")]
fn a_column_without_the_attribute_has_no_default() {
    #[derive(Table)]
    #[table(name = "samples")]
    struct Sample {
        id: i32,
        #[column(default_fn = i32::default)]
        from_rust: i32,
    }

    #[derive(Table)]
    #[table(view, name = "totals")]
    struct Total {
        cents: i64,
    }

    assert_eq!(defaults(samples), [None, None]);
    assert_eq!(defaults(totals), [None]);
}

#[test]
fn an_insert_leaves_the_default_to_the_database() {
    #[derive(Table)]
    #[table(name = "samples")]
    struct Sample {
        #[column(default = 10)]
        count: i32,
        name: String,
    }

    let row = PartialRow::new(samples).set(samples.name, "John");
    let (sql, _) = insert(samples).values(&row).to_sql();
    assert_eq!(
        sql,
        r#"insert into "samples" ("count", "name") values (default, $1)"#
    );
}
