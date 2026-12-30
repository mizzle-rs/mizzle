//! Values written into the SQL by `inline_params`, read by Postgres. Each
//! literal must be the same value as the binary parameter.

mod common;

use common::connect;
use mizzle::prelude::*;
use mizzle::{Interval, Line, Numeric, Point, TimeTz};
use mizzle_postgres::Database;

/// A value that is already a [`Value`], such as a time outside jiff's range.
#[derive(Clone)]
struct Raw(Value);

impl IntoValue for Raw {
    fn into_value(self) -> Value {
        self.0
    }
}

/// Session settings that change how Postgres reads a text without a clear
/// form.
const UNUSUAL_SETTINGS: &str = "
    set standard_conforming_strings = off;
    set datestyle = 'SQL, DMY';
    set intervalstyle = 'sql_standard';
    set time zone 'America/New_York';
";

/// Checks that Postgres reads the literal of `value` as it reads the binary
/// parameter. The texts are compared too, because `1 mon` equals `30 days`.
/// `pg_type` is the name in `pg_type`, such as `int4` or `_int4` for an array.
#[expect(clippy::unwrap_used, reason = "a failed query fails the test loudly")]
async fn assert_same_value(db: &Database, pg_type: &str, value: impl IntoValue) {
    let value = Raw(value.into_value());
    let inlined = || sql!(Raw, "{}", value.clone()).inline_params();
    let query = sql!(
        "select {}::{}::text, {}::{}::text",
        inlined(),
        identifier(pg_type),
        value.clone(),
        identifier(pg_type)
    );
    let (literal, parameter): (Option<String>, Option<String>) =
        db.execute(query).rows().one().await.unwrap();
    assert_eq!(literal, parameter, "{:?} as `{pg_type}`", value.0);

    let has_no_equals = matches!(pg_type, "json" | "point" | "_point" | "_line");
    if value.0 == Value::Null || has_no_equals {
        return;
    }
    // Without a cast, as in a query: `real = 0.1` is false.
    let query = sql!(
        "select {} = {}::{}",
        inlined(),
        value.clone(),
        identifier(pg_type)
    );
    let (equal,): (bool,) = db.execute(query).rows().one().await.unwrap();
    assert!(equal, "{:?} as `{pg_type}`", value.0);
}

#[expect(clippy::unwrap_used, reason = "fixed literals that parse")]
async fn assert_every_value_is_the_same(db: &Database) {
    assert_same_value(db, "int4", None::<i32>).await;
    for value in [true, false] {
        assert_same_value(db, "bool", value).await;
    }
    for value in [0, 7, -7, i16::MIN, i16::MAX] {
        assert_same_value(db, "int2", value).await;
    }
    for value in [0, 7, -7, i32::MIN, i32::MAX] {
        assert_same_value(db, "int4", value).await;
    }
    for value in [0, 7, -7, i64::MIN, i64::MAX] {
        assert_same_value(db, "int8", value).await;
    }
    let floats = [0.1, -2.5, 3.0, f32::MAX, f32::MIN_POSITIVE, f32::NAN];
    for value in floats {
        assert_same_value(db, "float4", value).await;
    }
    let doubles = [
        0.1,
        -0.0,
        1.0 / 3.0,
        f64::MAX,
        5e-324,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    for value in doubles {
        assert_same_value(db, "float8", value).await;
    }
    for value in ["0", "-1.50", "123456789012345678901234567890.1", "NaN"] {
        let value: Numeric = value.parse().unwrap();
        assert_same_value(db, "numeric", value).await;
    }
    assert_same_value(db, "bytea", vec![0_u8, 0x27, 0x5c, 0xff]).await;
    assert_same_value(db, "uuid", Raw(Value::Uuid([0x9a; 16]))).await;
    let json = r#"{"name": "O'Brien \" \\ \n", "tags": [null, 1]}"#;
    assert_same_value(db, "json", Raw(Value::Json(json.to_owned()))).await;
    assert_same_value(db, "jsonb", Raw(Value::Json(json.to_owned()))).await;

    assert_every_shape_is_the_same(db).await;
    assert_every_text_is_the_same(db).await;
    assert_every_time_is_the_same(db).await;
    assert_every_array_is_the_same(db).await;
}

async fn assert_every_shape_is_the_same(db: &Database) {
    let points = [(24.5, -49.6), (f64::MAX, 5e-324), (f64::NAN, f64::INFINITY)];
    for (x, y) in points {
        assert_same_value(db, "point", Point { x, y }).await;
        assert_same_value(db, "_point", vec![Point { x, y }]).await;
    }
    let line = Line {
        a: 0.1,
        b: -1.0,
        c: f64::NEG_INFINITY,
    };
    assert_same_value(db, "line", line).await;
    assert_same_value(db, "_line", vec![line]).await;
}

const TEXTS: [&str; 17] = [
    "",
    "John",
    "O'Brien",
    "'; drop table notes; --",
    r"\",
    r"\'",
    r"\'; drop table notes; --",
    r"\\''",
    r"\x41\101\n",
    "a\nb\tc",
    "\"quoted\"",
    "$1 $$ {} */",
    "NULL",
    "a,b",
    "{c}",
    " space ",
    "zażółć 🦀",
];

async fn assert_every_text_is_the_same(db: &Database) {
    for value in TEXTS {
        assert_same_value(db, "text", value).await;
    }
}

async fn assert_every_time_is_the_same(db: &Database) {
    const DAY_MICROS: i64 = 86_400_000_000;
    // Both ends of Postgres's range, year 1 BC and leap days. A month and a day
    // that could be swapped are in `1`: 2 January.
    let days = [
        -2_451_545,
        -730_120,
        -730_119,
        -36_466,
        -1,
        0,
        1,
        59,
        60,
        366,
        36_584,
        2_921_940,
        2_145_031_948,
        i32::MIN,
        i32::MAX,
    ];
    for value in days {
        assert_same_value(db, "date", Raw(Value::Date(value))).await;
    }
    // A date in every few months from the first one of Postgres to the year 10213.
    let spread = (-2_451_545..3_000_000).step_by(101);
    let spread: Vec<Raw> = spread.map(|day| Raw(Value::Date(day))).collect();
    assert_same_value(db, "_date", spread).await;
    let micros = [
        -211_813_488_000_000_000,
        -730_120 * DAY_MICROS - 1,
        -1,
        0,
        DAY_MICROS + 1_500_000,
        9_223_371_331_199_999_999,
        i64::MIN,
        i64::MAX,
    ];
    for value in micros {
        assert_same_value(db, "timestamp", Raw(Value::Timestamp(value))).await;
        assert_same_value(db, "timestamptz", Raw(Value::TimestampTz(value))).await;
    }
    for value in [0, 1, 45_296_789_000, DAY_MICROS] {
        assert_same_value(db, "time", Raw(Value::Time(value))).await;
    }
    // The largest offsets of Postgres, and one with seconds.
    for offset_seconds in [-57_599, -7_200, -1, 0, 19_815, 57_599] {
        for microseconds in [0, 45_296_789_000, DAY_MICROS] {
            let value = TimeTz {
                microseconds,
                offset_seconds,
            };
            assert_same_value(db, "timetz", value).await;
            assert_same_value(db, "_timetz", vec![value]).await;
        }
    }
    // Postgres reads at most `i32::MAX` hours, also of its own output.
    let longest_clock = i64::from(i32::MAX) * 3_600_000_000;
    let intervals = [
        (0, 0, 0),
        (14, 3, 14_706_000_000),
        (-14, 3, 1),
        (1, -3, -14_706_500_000),
        (-1, -1, -1),
        (0, 0, -longest_clock),
        (i32::MAX, i32::MIN, longest_clock),
        (i32::MAX, i32::MAX, i64::MAX),
        (i32::MIN, i32::MIN, i64::MIN),
    ];
    for (months, days, microseconds) in intervals {
        let value = Interval {
            months,
            days,
            microseconds,
        };
        assert_same_value(db, "interval", value).await;
    }
}

async fn assert_every_array_is_the_same(db: &Database) {
    assert_same_value(db, "_text", TEXTS.to_vec()).await;
    assert_same_value(db, "_text", vec![Some("a"), None]).await;
    assert_same_value(db, "_text", vec![vec!["a", "b"], vec!["c,", "\""]]).await;
    assert_same_value(db, "_text", Vec::<String>::new()).await;
    assert_same_value(db, "_int4", Vec::<Vec<i32>>::new()).await;
    assert_same_value(db, "_int4", vec![Vec::<i32>::new(), Vec::new()]).await;
    assert_same_value(db, "_int8", vec![i64::MIN, -1, i64::MAX]).await;
    assert_same_value(db, "_float8", vec![0.1, f64::NAN, f64::NEG_INFINITY]).await;
    assert_same_value(db, "_bool", vec![true, false]).await;
    assert_same_value(db, "_bytea", vec![vec![0x5c_u8, 0x22], vec![]]).await;
    let times = [i64::MIN, -63_082_368_000_000_001, 1].map(|at| Raw(Value::TimestampTz(at)));
    assert_same_value(db, "_timestamptz", times.to_vec()).await;
    let interval = Interval {
        months: 1,
        days: -1,
        microseconds: 1,
    };
    assert_same_value(db, "_interval", vec![interval]).await;
}

#[tokio::test]
async fn a_literal_is_the_same_value_as_the_parameter() {
    let db = connect("").await;
    assert_every_value_is_the_same(&db).await;
}

#[tokio::test]
async fn session_settings_do_not_change_a_literal() {
    let db = connect(UNUSUAL_SETTINGS).await;
    assert_every_value_is_the_same(&db).await;
}

#[tokio::test]
async fn a_text_with_a_zero_byte_is_refused() {
    // It would end the SQL text early.
    let db = connect("").await;
    let cut_off = sql!("select {}", "a\0b").inline_params();
    assert!(db.execute(cut_off).await.is_err());
}

#[tokio::test]
async fn a_negative_time_is_refused_as_a_literal_and_as_a_parameter() {
    let db = connect("").await;
    let before_midnight = || sql!("select {}::time", Raw(Value::Time(-1)));

    assert!(db.execute(before_midnight()).await.is_err());
    assert!(db.execute(before_midnight().inline_params()).await.is_err());
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "accounts")]
struct Account {
    #[column(primary_key)]
    id: i32,
    email: String,
    status: String,
}

const ACCOUNTS: &str = "
    create temporary table accounts (id integer primary key, email text not null, status text not null);
    create unique index on accounts (email) where status = 'active';
    insert into accounts values (1, 'john@example.com', 'active'), (2, 'jane@example.com', 'active');
";

#[tokio::test]
async fn a_statement_without_parameters_takes_a_value() {
    let db = connect("").await;
    // `SET` takes no parameters.
    let set = |name| sql!("set application_name = {}", name);
    assert!(db.execute(set("it's rct")).await.is_err());
    db.execute(set("it's rct").inline_params()).await.unwrap();

    let show = sql!("select current_setting('application_name')");
    let (name,): (String,) = db.execute(show).rows().one().await.unwrap();
    assert_eq!(name, "it's rct");
}

#[tokio::test]
async fn target_where_with_a_value_keeps_matching_the_index() {
    let db = connect(ACCOUNTS).await;
    // More than the five runs after which Postgres plans without the values of
    // the parameters (decision #41).
    for id in 3..12 {
        let row = Account {
            id,
            email: "john@example.com".to_owned(),
            status: "active".to_owned(),
        };
        let conflict = DoNothing::target(accounts.email)
            .target_where(eq(accounts.status, "active").inline_params());
        let insert = db
            .insert(accounts)
            .values(&row)
            .on_conflict_do_nothing(conflict);
        assert_eq!(insert.await.unwrap(), 0);
    }
}

#[tokio::test]
async fn a_target_expression_with_a_value_keeps_matching_the_index() {
    let db = connect(ACCOUNTS).await;
    db.execute(sql!(
        "create unique index on accounts (status, (email || '/login'))"
    ))
    .await
    .unwrap();

    // More than five runs, as above.
    for id in 3..12 {
        let row = Account {
            id,
            email: "john@example.com".to_owned(),
            status: "active".to_owned(),
        };
        let login = sql!(String, "{} || {}", accounts.email, "/login").inline_params();
        let insert = db
            .insert(accounts)
            .values(&row)
            .on_conflict_do_nothing(DoNothing::target((accounts.status, login)));
        assert_eq!(insert.await.unwrap(), 0);
    }
}

#[tokio::test]
async fn a_group_key_with_a_value_matches_the_listed_expression() {
    let db = connect(ACCOUNTS).await;
    let first_letter = |inline: bool| {
        let key = sql!(String, "left({}, {})", accounts.email, 1);
        if inline { key.inline_params() } else { key }
    };
    let grouped = |inline| {
        db.select((first_letter(inline), count()))
            .from(accounts)
            .group_by(first_letter(inline))
    };

    // With parameters, `left(email, $1)` and `left(email, $2)` differ.
    assert!(grouped(false).all().await.is_err());
    assert_eq!(grouped(true).all().await.unwrap(), [("j".to_owned(), 2)]);
}
