//! Columns with a default, ported from Drizzle's
//! `drizzle-kit/tests/postgres/pg-defaults.test.ts`. The columns of one table are
//! the checks of one Drizzle test, without those that differ only in a mode of
//! JavaScript, such as `bigint({ mode: 'number' })`.
//!
//! The texts that differ from Drizzle's are explained in decision #126.
//! `mizzle-postgres/tests/column_default.rs` reads the stored values back.

#![expect(clippy::unwrap_used, reason = "the helpers of a test fail it loudly")]

mod migration;

use jiff::Timestamp;
use jiff::civil::{Date, DateTime, Time, date, time};
use migration::{create, migrate, run, snapshot};
use mizzle::prelude::*;
use mizzle::{Interval, IntoSchemaTable, Line, Numeric, Point, Schema, TimeTz};
use mizzle_kit::Snapshot;
use serde_json::{Value as Json, json};
use uuid::Uuid;

#[derive(Table)]
#[table(name = "table")]
struct Empty {}

/// Checks the type and the default of every column of `with_defaults`, whose name
/// is `table`: when the table is created, when the columns are added to it, when they
/// get only their defaults, and when a row takes all of its defaults.
async fn assert_defaults<T: Table + IntoSchemaTable>(with_defaults: T, expected: &[&str]) {
    assert_defaults_with_types(with_defaults, &[], expected).await;
}

/// As [`assert_defaults`], for columns whose types `create_types` creates.
async fn assert_defaults_with_types<T: Table + IntoSchemaTable>(
    with_defaults: T,
    create_types: &[&str],
    expected: &[&str],
) {
    let columns: Vec<String> = T::COLUMNS
        .iter()
        .zip(expected)
        .map(|(column, sql)| format!("\"{}\" {sql} NOT NULL", column.name))
        .collect();
    assert_eq!(T::COLUMNS.len(), expected.len());
    let schema = Schema::new().table(with_defaults);

    let mut created = create(&schema).await;
    let lines = columns.join(",\n\t");
    let create_table = format!("CREATE TABLE \"table\" (\n\t{lines}\n);\n");
    assert_eq!(created, [texts(create_types), vec![create_table]].concat());

    let mut added = texts(create_types);
    for column in &columns {
        added.push(format!("ALTER TABLE \"table\" ADD COLUMN {column};"));
    }
    assert_eq!(migrate(&Schema::new().table(table), &schema).await, added);

    let altered: Vec<String> = T::COLUMNS
        .iter()
        .zip(expected)
        .map(|(column, sql)| {
            let (_, default) = sql.split_once(" DEFAULT ").unwrap();
            let name = column.name;
            format!("ALTER TABLE \"table\" ALTER COLUMN \"{name}\" SET DEFAULT {default};")
        })
        .collect();
    let without_defaults = without_defaults(&snapshot(&schema));
    let statements = snapshot(&schema).statements_since(&without_defaults);
    assert_eq!(statements, altered);
    let create = without_defaults.statements_since(&snapshot(&Schema::new()));
    run(&[create, statements].concat()).await;

    created.push("INSERT INTO \"table\" DEFAULT VALUES".to_owned());
    run(&created).await;
}

fn without_defaults(snapshot: &Snapshot) -> Snapshot {
    let mut file: Json = serde_json::from_str(&snapshot.to_json().unwrap()).unwrap();
    for entity in file["ddl"].as_array_mut().unwrap() {
        if entity["entityType"] == "columns" {
            entity["default"] = Json::Null;
        }
    }
    Snapshot::from_json(&file.to_string()).unwrap()
}

fn texts(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|text| (*text).to_owned()).collect()
}

fn numeric(text: &str) -> Numeric {
    text.parse().unwrap()
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:56
#[tokio::test]
async fn integer() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(default = 10)]
        positive: i32,
        #[column(default = 0)]
        zero: i32,
        #[column(default = -10)]
        negative: i32,
        #[column(default = 10_000)]
        large: i32,
        #[column(default = -10_000)]
        small: i32,
    }

    assert_defaults(
        defaults,
        &[
            "integer DEFAULT 10",
            "integer DEFAULT 0",
            "integer DEFAULT -10",
            "integer DEFAULT 10000",
            "integer DEFAULT -10000",
        ],
    )
    .await;
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:70
#[tokio::test]
async fn integer_arrays() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(default = vec![])]
        empty: Vec<i32>,
        #[column(default = vec![10])]
        one: Vec<i32>,
        #[column(default = vec![])]
        empty_grid: Vec<Vec<i32>>,
        #[column(default = vec![vec![]])]
        empty_row: Vec<Vec<i32>>,
        #[column(default = vec![vec![1, 2]])]
        row: Vec<Vec<i32>>,
        #[column(default = vec![vec![1, 2], vec![1, 2]])]
        rows: Vec<Vec<i32>>,
        #[column(default = vec![vec![vec![1, 2]], vec![vec![1, 2]]])]
        cube: Vec<Vec<Vec<i32>>>,
    }

    assert_defaults(
        defaults,
        &[
            "integer[] DEFAULT '{}'::integer[]",
            "integer[] DEFAULT '{10}'::integer[]",
            "integer[][] DEFAULT '{}'::integer[]",
            "integer[][] DEFAULT '{}'::integer[]",
            "integer[][] DEFAULT '{{1,2}}'::integer[]",
            "integer[][] DEFAULT '{{1,2},{1,2}}'::integer[]",
            "integer[][][] DEFAULT '{{{1,2}},{{1,2}}}'::integer[]",
        ],
    )
    .await;
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:92
#[tokio::test]
async fn smallint() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(default = 32_767)]
        max: i16,
        #[column(default = -32_768)]
        min: i16,
    }

    assert_defaults(
        defaults,
        &["smallint DEFAULT 32767", "smallint DEFAULT -32768"],
    )
    .await;
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:102
#[tokio::test]
async fn smallint_arrays() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(default = vec![])]
        empty: Vec<i16>,
        #[column(default = vec![32_767])]
        one: Vec<i16>,
        #[column(default = vec![])]
        empty_grid: Vec<Vec<i16>>,
        #[column(default = vec![vec![]])]
        empty_row: Vec<Vec<i16>>,
        #[column(default = vec![vec![1, 2]])]
        row: Vec<Vec<i16>>,
        #[column(default = vec![vec![1, 2], vec![1, 2]])]
        rows: Vec<Vec<i16>>,
        #[column(default = vec![vec![vec![1, 2]], vec![vec![1, 2]]])]
        cube: Vec<Vec<Vec<i16>>>,
    }

    assert_defaults(
        defaults,
        &[
            "smallint[] DEFAULT '{}'::smallint[]",
            "smallint[] DEFAULT '{32767}'::smallint[]",
            "smallint[][] DEFAULT '{}'::smallint[]",
            "smallint[][] DEFAULT '{}'::smallint[]",
            "smallint[][] DEFAULT '{{1,2}}'::smallint[]",
            "smallint[][] DEFAULT '{{1,2},{1,2}}'::smallint[]",
            "smallint[][][] DEFAULT '{{{1,2}},{{1,2}}}'::smallint[]",
        ],
    )
    .await;
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:129
#[tokio::test]
async fn bigint() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(default = 9_007_199_254_740_991)]
        js_max: i64,
        #[column(default = -9_007_199_254_740_991)]
        js_min: i64,
        #[column(default = i64::MAX)]
        max: i64,
        #[column(default = i64::MIN)]
        min: i64,
    }

    assert_defaults(
        defaults,
        &[
            "bigint DEFAULT 9007199254740991",
            "bigint DEFAULT -9007199254740991",
            "bigint DEFAULT 9223372036854775807",
            "bigint DEFAULT -9223372036854775808",
        ],
    )
    .await;
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:148
#[tokio::test]
async fn bigint_arrays() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(default = vec![])]
        empty: Vec<i64>,
        #[column(default = vec![9_007_199_254_740_991])]
        js_max: Vec<i64>,
        #[column(default = vec![i64::MAX])]
        max: Vec<i64>,
        #[column(default = vec![])]
        empty_grid: Vec<Vec<i64>>,
        #[column(default = vec![vec![]])]
        empty_row: Vec<Vec<i64>>,
        #[column(default = vec![vec![1, 2], vec![1, 2]])]
        rows: Vec<Vec<i64>>,
        #[column(default = vec![vec![vec![1, 2]], vec![vec![1, 2]]])]
        cube: Vec<Vec<Vec<i64>>>,
        #[column(default = sql!("'{{}}'"))]
        sql: Vec<i64>,
        #[column(default = sql!("'{{}}'::bigint[]"))]
        sql_with_cast: Vec<i64>,
        #[column(default = sql!("'{{9223372036854775807}}'::bigint[]"))]
        sql_with_value: Vec<i64>,
    }

    assert_defaults(
        defaults,
        &[
            "bigint[] DEFAULT '{}'::bigint[]",
            "bigint[] DEFAULT '{9007199254740991}'::bigint[]",
            "bigint[] DEFAULT '{9223372036854775807}'::bigint[]",
            "bigint[][] DEFAULT '{}'::bigint[]",
            "bigint[][] DEFAULT '{}'::bigint[]",
            "bigint[][] DEFAULT '{{1,2},{1,2}}'::bigint[]",
            "bigint[][][] DEFAULT '{{{1,2}},{{1,2}}}'::bigint[]",
            "bigint[] DEFAULT '{}'::bigint[]",
            "bigint[] DEFAULT '{}'::bigint[]",
            "bigint[] DEFAULT '{9223372036854775807}'::bigint[]",
        ],
    )
    .await;
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:216. A serial is `not null`
// without the words, so this does not use `assert_defaults`.
#[tokio::test]
async fn serials() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(sql_type = "serial")]
        serial: i32,
        #[column(sql_type = "smallserial")]
        small: i16,
        #[column(sql_type = "bigserial")]
        big: i64,
    }

    let schema = Schema::new().table(defaults);
    assert_eq!(
        create(&schema).await,
        [
            "CREATE TABLE \"table\" (\n\t\"serial\" serial,\n\t\"small\" smallserial,\n\t\"big\" bigserial\n);\n"
        ]
    );
    assert_eq!(
        migrate(&Schema::new().table(table), &schema).await,
        [
            "ALTER TABLE \"table\" ADD COLUMN \"serial\" serial;",
            "ALTER TABLE \"table\" ADD COLUMN \"small\" smallserial;",
            "ALTER TABLE \"table\" ADD COLUMN \"big\" bigserial;",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:229
#[tokio::test]
async fn numeric_defaults() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(default = numeric("10.123"))]
        plain: Numeric,
        #[column(default = numeric("9223372036854775807"))]
        large: Numeric,
        #[column(sql_type = "numeric(6)", default = numeric("10.123"))]
        with_precision: Numeric,
        #[column(sql_type = "numeric(6, 2)", default = numeric("10.123"))]
        with_scale: Numeric,
        #[column(sql_type = "numeric(19)", default = numeric("9223372036854775807"))]
        large_with_precision: Numeric,
    }

    assert_defaults(
        defaults,
        &[
            "numeric DEFAULT '10.123'",
            "numeric DEFAULT '9223372036854775807'",
            "numeric(6) DEFAULT '10.123'",
            "numeric(6,2) DEFAULT '10.123'",
            "numeric(19) DEFAULT '9223372036854775807'",
        ],
    )
    .await;
}

fn prices() -> Vec<Numeric> {
    vec![numeric("10.123"), numeric("123.10")]
}

fn large_numbers() -> Vec<Numeric> {
    vec![
        numeric("9223372036854775807"),
        numeric("9223372036854775806"),
    ]
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:267
#[tokio::test]
async fn numeric_arrays() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(default = vec![])]
        empty: Vec<Numeric>,
        #[column(sql_type = "numeric(4, 2)[]", default = vec![])]
        empty_with_scale: Vec<Numeric>,
        #[column(sql_type = "numeric(4)[]", default = vec![])]
        empty_with_precision: Vec<Numeric>,
        #[column(default = prices())]
        two: Vec<Numeric>,
        #[column(sql_type = "numeric(6, 2)[]", default = prices())]
        two_with_scale: Vec<Numeric>,
        #[column(default = large_numbers())]
        large: Vec<Numeric>,
        #[column(sql_type = "numeric(19)[]", default = large_numbers())]
        large_with_precision: Vec<Numeric>,
        #[column(default = vec![])]
        empty_grid: Vec<Vec<Numeric>>,
        #[column(sql_type = "numeric(4, 2)[][]", default = vec![])]
        empty_grid_with_scale: Vec<Vec<Numeric>>,
        #[column(sql_type = "numeric(4)[][]", default = vec![])]
        empty_grid_with_precision: Vec<Vec<Numeric>>,
        #[column(default = vec![prices(), prices()])]
        grid: Vec<Vec<Numeric>>,
        #[column(sql_type = "numeric(6, 2)[][]", default = vec![prices(), prices()])]
        grid_with_scale: Vec<Vec<Numeric>>,
        #[column(default = vec![large_numbers(), large_numbers()])]
        large_grid: Vec<Vec<Numeric>>,
        #[column(sql_type = "numeric(19)[][]", default = vec![large_numbers(), large_numbers()])]
        large_grid_with_precision: Vec<Vec<Numeric>>,
    }

    assert_defaults(
        defaults,
        &[
            "numeric[] DEFAULT '{}'::numeric[]",
            "numeric(4,2)[] DEFAULT '{}'::numeric(4,2)[]",
            "numeric(4)[] DEFAULT '{}'::numeric(4)[]",
            "numeric[] DEFAULT '{10.123,123.10}'::numeric[]",
            "numeric(6,2)[] DEFAULT '{10.123,123.10}'::numeric(6,2)[]",
            "numeric[] DEFAULT '{9223372036854775807,9223372036854775806}'::numeric[]",
            "numeric(19)[] DEFAULT '{9223372036854775807,9223372036854775806}'::numeric(19)[]",
            "numeric[][] DEFAULT '{}'::numeric[]",
            "numeric(4,2)[][] DEFAULT '{}'::numeric(4,2)[]",
            "numeric(4)[][] DEFAULT '{}'::numeric(4)[]",
            "numeric[][] DEFAULT '{{10.123,123.10},{10.123,123.10}}'::numeric[]",
            "numeric(6,2)[][] DEFAULT '{{10.123,123.10},{10.123,123.10}}'::numeric(6,2)[]",
            "numeric[][] DEFAULT '{{9223372036854775807,9223372036854775806},{9223372036854775807,9223372036854775806}}'::numeric[]",
            "numeric(19)[][] DEFAULT '{{9223372036854775807,9223372036854775806},{9223372036854775807,9223372036854775806}}'::numeric(19)[]",
        ],
    )
    .await;
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:394
#[tokio::test]
async fn real_and_real_arrays() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(default = 1000.123)]
        one: f32,
        #[column(default = vec![])]
        empty: Vec<f32>,
        #[column(default = vec![1000.123, 10.2])]
        two: Vec<f32>,
        #[column(default = vec![])]
        empty_grid: Vec<Vec<f32>>,
        #[column(default = vec![vec![1000.123, 10.2], vec![1000.123, 10.2]])]
        grid: Vec<Vec<f32>>,
    }

    assert_defaults(
        defaults,
        &[
            "real DEFAULT 1000.123",
            "real[] DEFAULT '{}'::real[]",
            "real[] DEFAULT '{1000.123,10.2}'::real[]",
            "real[][] DEFAULT '{}'::real[]",
            "real[][] DEFAULT '{{1000.123,10.2},{1000.123,10.2}}'::real[]",
        ],
    )
    .await;
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:414
#[tokio::test]
async fn double_precision_and_double_precision_arrays() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(default = 10000.123)]
        one: f64,
        #[column(default = vec![])]
        empty: Vec<f64>,
        #[column(default = vec![10000.123])]
        list: Vec<f64>,
        #[column(default = vec![])]
        empty_grid: Vec<Vec<f64>>,
        #[column(default = vec![vec![10000.123, 10.1], vec![10000.123, 10.1]])]
        grid: Vec<Vec<f64>>,
    }

    assert_defaults(
        defaults,
        &[
            "double precision DEFAULT 10000.123",
            "double precision[] DEFAULT '{}'::double precision[]",
            "double precision[] DEFAULT '{10000.123}'::double precision[]",
            "double precision[][] DEFAULT '{}'::double precision[]",
            "double precision[][] DEFAULT '{{10000.123,10.1},{10000.123,10.1}}'::double precision[]",
        ],
    )
    .await;
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:438
#[tokio::test]
async fn boolean_and_boolean_arrays() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(default = true)]
        yes: bool,
        #[column(default = false)]
        no: bool,
        #[column(default = sql!("true"))]
        sql: bool,
        #[column(default = vec![])]
        empty: Vec<bool>,
        #[column(default = vec![true])]
        one: Vec<bool>,
        #[column(default = vec![])]
        empty_grid: Vec<Vec<bool>>,
        #[column(default = vec![vec![true], vec![false]])]
        grid: Vec<Vec<bool>>,
    }

    assert_defaults(
        defaults,
        &[
            "boolean DEFAULT true",
            "boolean DEFAULT false",
            "boolean DEFAULT true",
            "boolean[] DEFAULT '{}'::boolean[]",
            "boolean[] DEFAULT '{t}'::boolean[]",
            "boolean[][] DEFAULT '{}'::boolean[]",
            "boolean[][] DEFAULT '{{t},{f}}'::boolean[]",
        ],
    )
    .await;
}

/// The `enum` option of Drizzle's text columns.
#[derive(Clone, IntoValue, FromValue)]
enum Word {
    One,
    #[mizzle(label = r#"mo''",\`}{od"#)]
    WithBackslash,
    #[mizzle(label = r#"mo''",`}{od"#)]
    WithQuotes,
}

const COLORS: [&str; 7] = ["#6ddf5b", "#418536", "", "", "", "", ""];

// drizzle-kit/tests/postgres/pg-defaults.test.ts:460. Drizzle doubles the backslash
// of a text outside an array, which stores two.
#[tokio::test]
async fn char_and_char_arrays() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(sql_type = "char(15)", default = "text")]
        plain: String,
        #[column(sql_type = "char(15)", default = "text'text")]
        quote: String,
        #[column(sql_type = "char(15)", default = "text'text\"")]
        both_quotes: String,
        #[column(sql_type = "char(15)", default = r#"mo''",\`}{od"#)]
        backslash: String,
        #[column(sql_type = "char(15)", default = Word::One)]
        word: Word,
        #[column(sql_type = "char(15)", default = Word::WithBackslash)]
        word_with_backslash: Word,
        #[column(sql_type = "char(15)[]", default = vec![])]
        empty: Vec<String>,
        #[column(sql_type = "char(15)[]", default = texts(&["text"]))]
        one: Vec<String>,
        #[column(sql_type = "char(15)[]", default = texts(&[r"\"]))]
        array_backslash: Vec<String>,
        #[column(sql_type = "char(15)[]", default = texts(&["'"]))]
        array_quote: Vec<String>,
        #[column(sql_type = "char(15)[]", default = vec![Word::One])]
        words: Vec<Word>,
        #[column(sql_type = "char(15)[]", default = vec![Word::WithQuotes])]
        words_with_quotes: Vec<Word>,
        #[column(sql_type = "char(15)[][]", default = vec![])]
        empty_grid: Vec<Vec<String>>,
        #[column(sql_type = "char(15)[][]", default = vec![texts(&[r"text\"]), texts(&["text"])])]
        grid: Vec<Vec<String>>,
        #[column(
            sql_type = "char(15)[][]",
            default = vec![vec![Word::WithQuotes], vec![Word::WithQuotes]]
        )]
        word_grid: Vec<Vec<Word>>,
        #[column(sql_type = "char(7)[]", default = texts(&COLORS))]
        colors: Vec<String>,
        #[column(sql_type = "char(15)", default = "")]
        nothing: String,
    }

    assert_defaults(
        defaults,
        &[
            "char(15) DEFAULT 'text'",
            "char(15) DEFAULT 'text''text'",
            "char(15) DEFAULT 'text''text\"'",
            r#"char(15) DEFAULT 'mo''''",\`}{od'"#,
            "char(15) DEFAULT 'one'",
            r#"char(15) DEFAULT 'mo''''",\`}{od'"#,
            "char(15)[] DEFAULT '{}'::char(15)[]",
            "char(15)[] DEFAULT '{text}'::char(15)[]",
            r#"char(15)[] DEFAULT '{"\\"}'::char(15)[]"#,
            "char(15)[] DEFAULT '{''}'::char(15)[]",
            "char(15)[] DEFAULT '{one}'::char(15)[]",
            r#"char(15)[] DEFAULT '{"mo''''\",`}{od"}'::char(15)[]"#,
            "char(15)[][] DEFAULT '{}'::char(15)[]",
            r#"char(15)[][] DEFAULT '{{"text\\"},{text}}'::char(15)[]"#,
            r#"char(15)[][] DEFAULT '{{"mo''''\",`}{od"},{"mo''''\",`}{od"}}'::char(15)[]"#,
            r##"char(7)[] DEFAULT '{#6ddf5b,#418536,"","","","",""}'::char(7)[]"##,
            "char(15) DEFAULT ''",
        ],
    )
    .await;
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:549
#[tokio::test]
async fn varchar_and_varchar_arrays() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(sql_type = "varchar(256)", default = "text")]
        plain: String,
        #[column(sql_type = "varchar(256)", default = "text'text")]
        quote: String,
        #[column(sql_type = "varchar(256)", default = "text'text\"")]
        both_quotes: String,
        #[column(sql_type = "varchar(256)", default = r#"mo''",\`}{od"#)]
        backslash: String,
        #[column(sql_type = "varchar(256)", default = Word::One)]
        word: Word,
        #[column(sql_type = "varchar(256)", default = Word::WithBackslash)]
        word_with_backslash: Word,
        #[column(sql_type = "varchar(256)[]", default = vec![])]
        empty: Vec<String>,
        #[column(sql_type = "varchar(256)[]", default = texts(&["text"]))]
        one: Vec<String>,
        #[column(sql_type = "varchar(256)[]", default = texts(&[r"text'\text"]))]
        array_backslash: Vec<String>,
        #[column(sql_type = "varchar(256)[]", default = texts(&["text'text\""]))]
        array_quotes: Vec<String>,
        #[column(sql_type = "varchar(256)[]", default = vec![Word::One])]
        words: Vec<Word>,
        #[column(sql_type = "varchar(256)[]", default = vec![Word::WithQuotes])]
        words_with_quotes: Vec<Word>,
        #[column(sql_type = "varchar(256)[][]", default = vec![])]
        empty_grid: Vec<Vec<String>>,
        #[column(sql_type = "varchar(256)[][]", default = vec![texts(&[r"text\"]), texts(&["text"])])]
        grid: Vec<Vec<String>>,
        #[column(
            sql_type = "varchar(256)[][]",
            default = vec![vec![Word::WithQuotes], vec![Word::WithQuotes]]
        )]
        word_grid: Vec<Vec<Word>>,
        #[column(sql_type = "varchar(7)[]", default = texts(&COLORS))]
        colors: Vec<String>,
    }

    assert_defaults(
        defaults,
        &[
            "varchar(256) DEFAULT 'text'",
            "varchar(256) DEFAULT 'text''text'",
            "varchar(256) DEFAULT 'text''text\"'",
            r#"varchar(256) DEFAULT 'mo''''",\`}{od'"#,
            "varchar(256) DEFAULT 'one'",
            r#"varchar(256) DEFAULT 'mo''''",\`}{od'"#,
            "varchar(256)[] DEFAULT '{}'::varchar(256)[]",
            "varchar(256)[] DEFAULT '{text}'::varchar(256)[]",
            r#"varchar(256)[] DEFAULT '{"text''\\text"}'::varchar(256)[]"#,
            r#"varchar(256)[] DEFAULT '{"text''text\""}'::varchar(256)[]"#,
            "varchar(256)[] DEFAULT '{one}'::varchar(256)[]",
            r#"varchar(256)[] DEFAULT '{"mo''''\",`}{od"}'::varchar(256)[]"#,
            "varchar(256)[][] DEFAULT '{}'::varchar(256)[]",
            r#"varchar(256)[][] DEFAULT '{{"text\\"},{text}}'::varchar(256)[]"#,
            r#"varchar(256)[][] DEFAULT '{{"mo''''\",`}{od"},{"mo''''\",`}{od"}}'::varchar(256)[]"#,
            r##"varchar(7)[] DEFAULT '{#6ddf5b,#418536,"","","","",""}'::varchar(7)[]"##,
        ],
    )
    .await;
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:637
#[tokio::test]
async fn text_and_text_arrays() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(default = "text")]
        plain: String,
        #[column(default = "text'text")]
        quote: String,
        #[column(default = "text'text\"")]
        both_quotes: String,
        #[column(default = r#"mo''",\`}{od"#)]
        backslash: String,
        #[column(default = Word::One)]
        word: Word,
        #[column(default = Word::WithBackslash)]
        word_with_backslash: Word,
        #[column(default = vec![])]
        empty: Vec<String>,
        #[column(default = texts(&["text"]))]
        one: Vec<String>,
        #[column(default = texts(&[r"text'\text"]))]
        array_backslash: Vec<String>,
        #[column(default = texts(&["text'text\""]))]
        array_quotes: Vec<String>,
        #[column(default = vec![Word::One])]
        words: Vec<Word>,
        #[column(default = vec![])]
        empty_grid: Vec<Vec<String>>,
        #[column(default = vec![texts(&[r"text\"]), texts(&["text"])])]
        grid: Vec<Vec<String>>,
        #[column(default = sql!("gen_random_uuid()"))]
        sql: String,
        #[column(default = texts(&COLORS))]
        colors: Vec<String>,
    }

    assert_defaults(
        defaults,
        &[
            "text DEFAULT 'text'",
            "text DEFAULT 'text''text'",
            "text DEFAULT 'text''text\"'",
            r#"text DEFAULT 'mo''''",\`}{od'"#,
            "text DEFAULT 'one'",
            r#"text DEFAULT 'mo''''",\`}{od'"#,
            "text[] DEFAULT '{}'::text[]",
            "text[] DEFAULT '{text}'::text[]",
            r#"text[] DEFAULT '{"text''\\text"}'::text[]"#,
            r#"text[] DEFAULT '{"text''text\""}'::text[]"#,
            "text[] DEFAULT '{one}'::text[]",
            "text[][] DEFAULT '{}'::text[]",
            r#"text[][] DEFAULT '{{"text\\"},{text}}'::text[]"#,
            "text DEFAULT gen_random_uuid()",
            r##"text[] DEFAULT '{#6ddf5b,#418536,"","","","",""}'::text[]"##,
        ],
    )
    .await;
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:709. serde_json sorts the keys of
// an object, where Drizzle keeps their order.
#[tokio::test]
async fn json_and_json_arrays() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(sql_type = "json", default = json!({}))]
        empty_object: serde_json::Value,
        #[column(sql_type = "json", default = json!([]))]
        empty_list: serde_json::Value,
        #[column(sql_type = "json", default = json!([1, 2, 3]))]
        list: serde_json::Value,
        #[column(sql_type = "json", default = json!({ "key": "value" }))]
        object: serde_json::Value,
        #[column(sql_type = "json", default = json!({ "key": "val'ue" }))]
        quote: serde_json::Value,
        #[column(sql_type = "json", default = json!({ "key": r#"mo''",`}{od"# }))]
        both_quotes: serde_json::Value,
        #[column(sql_type = "json", default = json!({ "key": r#"mo",\`}{od"# }))]
        backslash: serde_json::Value,
        #[column(sql_type = "json", default = json!({ "b": 2, "a": 1 }))]
        two_keys: serde_json::Value,
        #[column(sql_type = "json[]", default = vec![])]
        empty: Vec<serde_json::Value>,
        #[column(sql_type = "json[]", default = vec![json!({ "key": "value" })])]
        objects: Vec<serde_json::Value>,
        #[column(sql_type = "json[]", default = vec![json!({ "key": "val'ue" })])]
        quotes: Vec<serde_json::Value>,
    }

    assert_defaults(
        defaults,
        &[
            "json DEFAULT '{}'",
            "json DEFAULT '[]'",
            "json DEFAULT '[1,2,3]'",
            r#"json DEFAULT '{"key":"value"}'"#,
            r#"json DEFAULT '{"key":"val''ue"}'"#,
            r#"json DEFAULT '{"key":"mo''''\",`}{od"}'"#,
            r#"json DEFAULT '{"key":"mo\",\\`}{od"}'"#,
            r#"json DEFAULT '{"a":1,"b":2}'"#,
            "json[] DEFAULT '{}'::json[]",
            r#"json[] DEFAULT '{"{\"key\":\"value\"}"}'::json[]"#,
            r#"json[] DEFAULT '{"{\"key\":\"val''ue\"}"}'::json[]"#,
        ],
    )
    .await;
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:746
#[tokio::test]
async fn jsonb_and_jsonb_arrays() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(default = json!({}))]
        empty_object: serde_json::Value,
        #[column(default = json!([]))]
        empty_list: serde_json::Value,
        #[column(default = json!([1, 2, 3]))]
        list: serde_json::Value,
        #[column(default = json!({ "key": "value" }))]
        object: serde_json::Value,
        #[column(default = json!({ "key": "val'ue" }))]
        quote: serde_json::Value,
        #[column(default = json!({ "key": r#"mo''",`}{od"# }))]
        both_quotes: serde_json::Value,
        #[column(default = json!({ "key": r#"mo",\`}{od"# }))]
        backslash: serde_json::Value,
        #[column(default = json!({ "b": 2, "a": 1 }))]
        two_keys: serde_json::Value,
        #[column(default = vec![])]
        empty: Vec<serde_json::Value>,
        #[column(default = vec![])]
        empty_grid: Vec<Vec<serde_json::Value>>,
        #[column(default = json!({ "confirmed": true, "not_received": true }))]
        flags: serde_json::Value,
    }

    assert_defaults(
        defaults,
        &[
            "jsonb DEFAULT '{}'",
            "jsonb DEFAULT '[]'",
            "jsonb DEFAULT '[1,2,3]'",
            r#"jsonb DEFAULT '{"key":"value"}'"#,
            r#"jsonb DEFAULT '{"key":"val''ue"}'"#,
            r#"jsonb DEFAULT '{"key":"mo''''\",`}{od"}'"#,
            r#"jsonb DEFAULT '{"key":"mo\",\\`}{od"}'"#,
            r#"jsonb DEFAULT '{"a":1,"b":2}'"#,
            "jsonb[] DEFAULT '{}'::jsonb[]",
            "jsonb[][] DEFAULT '{}'::jsonb[]",
            r#"jsonb DEFAULT '{"confirmed":true,"not_received":true}'"#,
        ],
    )
    .await;
}

const LOCAL_TIME: DateTime = date(2025, 5, 23).at(12, 53, 53, 115_000_000);

fn instant() -> Timestamp {
    "2025-05-23T12:53:53.115Z".parse().unwrap()
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:778. Drizzle keeps the offset of a
// text such as `12:53:53+03:00`. A `Timestamp` has none, so it is written in UTC.
#[tokio::test]
async fn timestamp_and_timestamp_arrays() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(sql_type = "timestamp", default = LOCAL_TIME)]
        local: DateTime,
        #[column(sql_type = "timestamp(3) with time zone", default = instant())]
        zoned: Timestamp,
        #[column(sql_type = "timestamp", default = sql!("now()"))]
        local_now: DateTime,
        #[column(sql_type = "timestamp(3) with time zone", default = sql!("now()"))]
        zoned_now: Timestamp,
        #[column(sql_type = "timestamp[]", default = vec![])]
        empty: Vec<DateTime>,
        #[column(sql_type = "timestamp(3) with time zone[]", default = vec![])]
        empty_zoned: Vec<Timestamp>,
        #[column(sql_type = "timestamp(5)[]", default = vec![LOCAL_TIME])]
        list: Vec<DateTime>,
        #[column(sql_type = "timestamp(3) with time zone[]", default = vec![instant()])]
        zoned_list: Vec<Timestamp>,
        #[column(sql_type = "timestamp[][]", default = vec![])]
        empty_grid: Vec<Vec<DateTime>>,
        #[column(sql_type = "timestamp(3) with time zone[][]", default = vec![])]
        empty_zoned_grid: Vec<Vec<Timestamp>>,
        #[column(sql_type = "timestamp[][]", default = vec![vec![LOCAL_TIME]])]
        grid: Vec<Vec<DateTime>>,
        #[column(sql_type = "timestamp(3) with time zone[][]", default = vec![vec![instant()]])]
        zoned_grid: Vec<Vec<Timestamp>>,
    }

    assert_defaults(
        defaults,
        &[
            "timestamp DEFAULT '2025-05-23 12:53:53.115'",
            "timestamp(3) with time zone DEFAULT '2025-05-23 12:53:53.115+00'",
            "timestamp DEFAULT now()",
            "timestamp(3) with time zone DEFAULT now()",
            "timestamp[] DEFAULT '{}'::timestamp[]",
            "timestamp(3) with time zone[] DEFAULT '{}'::timestamp(3) with time zone[]",
            "timestamp(5)[] DEFAULT '{\"2025-05-23 12:53:53.115\"}'::timestamp(5)[]",
            "timestamp(3) with time zone[] DEFAULT '{\"2025-05-23 12:53:53.115+00\"}'::timestamp(3) with time zone[]",
            "timestamp[][] DEFAULT '{}'::timestamp[]",
            "timestamp(3) with time zone[][] DEFAULT '{}'::timestamp(3) with time zone[]",
            "timestamp[][] DEFAULT '{{\"2025-05-23 12:53:53.115\"}}'::timestamp[]",
            "timestamp(3) with time zone[][] DEFAULT '{{\"2025-05-23 12:53:53.115+00\"}}'::timestamp(3) with time zone[]",
        ],
    )
    .await;
}

const CLOCK: Time = time(15, 50, 33, 0);

fn zoned_clock(offset_hours: i32) -> TimeTz {
    TimeTz {
        microseconds: ((15 * 60 + 50) * 60 + 33) * 1_000_000 + 123_000,
        offset_seconds: offset_hours * 3600,
    }
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:910. A `TimeTz` writes its offset
// with seconds, Drizzle writes the text it gets, such as `+03`.
#[tokio::test]
async fn time_and_time_arrays() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(default = CLOCK)]
        clock: Time,
        #[column(sql_type = "time(3) with time zone", default = zoned_clock(0))]
        utc: TimeTz,
        #[column(sql_type = "time(3) with time zone", default = zoned_clock(3))]
        zoned: TimeTz,
        #[column(default = sql!("now()"))]
        now: Time,
        #[column(sql_type = "time(3) with time zone", default = sql!("now()"))]
        zoned_now: TimeTz,
        #[column(default = vec![])]
        empty: Vec<Time>,
        #[column(sql_type = "time(3) with time zone[]", default = vec![])]
        empty_zoned: Vec<TimeTz>,
        #[column(sql_type = "time(3)[]", default = vec![CLOCK])]
        list: Vec<Time>,
        #[column(sql_type = "time(3) with time zone[]", default = vec![zoned_clock(0)])]
        zoned_list: Vec<TimeTz>,
        #[column(default = vec![])]
        empty_grid: Vec<Vec<Time>>,
        #[column(sql_type = "time(3) with time zone[][]", default = vec![])]
        empty_zoned_grid: Vec<Vec<TimeTz>>,
        #[column(default = vec![vec![CLOCK]])]
        grid: Vec<Vec<Time>>,
        #[column(sql_type = "time(3) with time zone[][]", default = vec![vec![zoned_clock(0)]])]
        zoned_grid: Vec<Vec<TimeTz>>,
    }

    assert_defaults(
        defaults,
        &[
            "time DEFAULT '15:50:33'",
            "time(3) with time zone DEFAULT '15:50:33.123+00:00:00'",
            "time(3) with time zone DEFAULT '15:50:33.123+03:00:00'",
            "time DEFAULT now()",
            "time(3) with time zone DEFAULT now()",
            "time[] DEFAULT '{}'::time[]",
            "time(3) with time zone[] DEFAULT '{}'::time(3) with time zone[]",
            "time(3)[] DEFAULT '{15:50:33}'::time(3)[]",
            "time(3) with time zone[] DEFAULT '{15:50:33.123+00:00:00}'::time(3) with time zone[]",
            "time[][] DEFAULT '{}'::time[]",
            "time(3) with time zone[][] DEFAULT '{}'::time(3) with time zone[]",
            "time[][] DEFAULT '{{15:50:33}}'::time[]",
            "time(3) with time zone[][] DEFAULT '{{15:50:33.123+00:00:00}}'::time(3) with time zone[]",
        ],
    )
    .await;
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:972
#[tokio::test]
async fn date_and_date_arrays() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(default = date(2025, 5, 23))]
        day: Date,
        #[column(default = sql!("now()"))]
        today: Date,
        #[column(default = vec![])]
        empty: Vec<Date>,
        #[column(default = vec![date(2025, 5, 23)])]
        list: Vec<Date>,
        #[column(default = vec![])]
        empty_grid: Vec<Vec<Date>>,
        #[column(default = vec![vec![date(2025, 5, 23)]])]
        grid: Vec<Vec<Date>>,
    }

    assert_defaults(
        defaults,
        &[
            "date DEFAULT '2025-05-23'",
            "date DEFAULT now()",
            "date[] DEFAULT '{}'::date[]",
            "date[] DEFAULT '{2025-05-23}'::date[]",
            "date[][] DEFAULT '{}'::date[]",
            "date[][] DEFAULT '{{2025-05-23}}'::date[]",
        ],
    )
    .await;
}

const ONE_DAY: Interval = Interval {
    months: 0,
    days: 1,
    microseconds: 0,
};

const ONE_DAY_THREE_SECONDS: Interval = Interval {
    months: 0,
    days: 1,
    microseconds: 3_000_000,
};

// drizzle-kit/tests/postgres/pg-defaults.test.ts:1019. An `Interval` writes all of
// its parts, Drizzle writes the text it gets, such as `1 day`.
#[tokio::test]
async fn interval_and_interval_arrays() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(default = ONE_DAY)]
        one: Interval,
        #[column(default = sql!("'1 day'"))]
        sql: Interval,
        #[column(sql_type = "interval day to second(3)", default = ONE_DAY_THREE_SECONDS)]
        fields: Interval,
        #[column(default = vec![])]
        empty: Vec<Interval>,
        #[column(sql_type = "interval day to second(3)[]", default = vec![])]
        empty_fields: Vec<Interval>,
        #[column(default = vec![ONE_DAY])]
        list: Vec<Interval>,
        #[column(sql_type = "interval day to second(3)[]", default = vec![ONE_DAY_THREE_SECONDS])]
        fields_list: Vec<Interval>,
        #[column(default = vec![])]
        empty_grid: Vec<Vec<Interval>>,
        #[column(sql_type = "interval day to second(3)[][]", default = vec![])]
        empty_fields_grid: Vec<Vec<Interval>>,
        #[column(default = vec![vec![ONE_DAY]])]
        grid: Vec<Vec<Interval>>,
        #[column(
            sql_type = "interval day to second(3)[][]",
            default = vec![vec![ONE_DAY_THREE_SECONDS]]
        )]
        fields_grid: Vec<Vec<Interval>>,
    }

    assert_defaults(
        defaults,
        &[
            "interval DEFAULT '+0 mons +1 days +00:00:00'",
            "interval DEFAULT '1 day'",
            "interval day to second(3) DEFAULT '+0 mons +1 days +00:00:03'",
            "interval[] DEFAULT '{}'::interval[]",
            "interval day to second(3)[] DEFAULT '{}'::interval day to second(3)[]",
            "interval[] DEFAULT '{\"+0 mons +1 days +00:00:00\"}'::interval[]",
            "interval day to second(3)[] DEFAULT '{\"+0 mons +1 days +00:00:03\"}'::interval day to second(3)[]",
            "interval[][] DEFAULT '{}'::interval[]",
            "interval day to second(3)[][] DEFAULT '{}'::interval day to second(3)[]",
            "interval[][] DEFAULT '{{\"+0 mons +1 days +00:00:00\"}}'::interval[]",
            "interval day to second(3)[][] DEFAULT '{{\"+0 mons +1 days +00:00:03\"}}'::interval day to second(3)[]",
        ],
    )
    .await;
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:1071
#[tokio::test]
async fn point_and_point_arrays() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(default = Point { x: 1.0, y: 2.0 })]
        one: Point,
        #[column(default = vec![])]
        empty: Vec<Point>,
        #[column(default = vec![Point { x: 1.0, y: 2.0 }])]
        list: Vec<Point>,
        #[column(default = vec![])]
        empty_grid: Vec<Vec<Point>>,
        #[column(default = vec![vec![Point { x: 1.0, y: 2.0 }]])]
        grid: Vec<Vec<Point>>,
    }

    assert_defaults(
        defaults,
        &[
            "point DEFAULT '(1,2)'",
            "point[] DEFAULT '{}'::point[]",
            "point[] DEFAULT '{\"(1,2)\"}'::point[]",
            "point[][] DEFAULT '{}'::point[]",
            "point[][] DEFAULT '{{\"(1,2)\"}}'::point[]",
        ],
    )
    .await;
}

const LINE: Line = Line {
    a: 1.0,
    b: 2.0,
    c: 3.0,
};

// drizzle-kit/tests/postgres/pg-defaults.test.ts:1107
#[tokio::test]
async fn line_and_line_arrays() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(default = LINE)]
        one: Line,
        #[column(default = vec![])]
        empty: Vec<Line>,
        #[column(default = vec![LINE])]
        list: Vec<Line>,
        #[column(default = vec![])]
        empty_grid: Vec<Vec<Line>>,
        #[column(default = vec![vec![LINE]])]
        grid: Vec<Vec<Line>>,
    }

    assert_defaults(
        defaults,
        &[
            "line DEFAULT '{1,2,3}'",
            "line[] DEFAULT '{}'::line[]",
            "line[] DEFAULT '{\"{1,2,3}\"}'::line[]",
            "line[][] DEFAULT '{}'::line[]",
            "line[][] DEFAULT '{{\"{1,2,3}\"}}'::line[]",
        ],
    )
    .await;
}

const ID: Uuid = Uuid::from_u128(0x550e_8400_e29b_41d4_a716_4466_5544_0000);

/// The labels of `:1148` and `:1680` in Drizzle.
#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "mood_enum")]
enum Mood {
    Sad,
    Ok,
    #[mizzle(label = r"ha\ppy")]
    Happy,
    #[mizzle(label = r#"text'text""#)]
    Quotes,
    #[mizzle(label = r#"no,''"`rm"#)]
    Comma,
    #[mizzle(label = r#"mo''",\`}{od"#)]
    Braces,
    #[mizzle(label = "mo`od")]
    Backtick,
}

const CREATE_MOOD: &str = r#"CREATE TYPE "mood_enum" AS ENUM('sad', 'ok', 'ha\ppy', 'text''text"', 'no,''''"`rm', 'mo''''",\`}{od', 'mo`od');"#;

// drizzle-kit/tests/postgres/pg-defaults.test.ts:1148
#[tokio::test]
async fn enum_and_enum_arrays() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "mood-enum2")]
    enum Mood2 {
        Sad,
        Ok,
    }
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(default = Mood::Ok)]
        ok: Mood,
        #[column(default = Mood2::Ok)]
        other: Mood2,
        #[column(default = Mood::Happy)]
        backslash: Mood,
        #[column(default = Mood::Braces)]
        braces: Mood,
        #[column(default = Mood::Quotes)]
        quotes: Mood,
        #[column(default = vec![])]
        empty: Vec<Mood>,
        #[column(default = vec![Mood::Ok])]
        one: Vec<Mood>,
        #[column(default = vec![Mood::Happy])]
        backslashes: Vec<Mood>,
        #[column(default = vec![Mood::Backtick])]
        backticks: Vec<Mood>,
        #[column(default = vec![])]
        empty_grid: Vec<Vec<Mood>>,
        #[column(default = vec![vec![Mood::Ok]])]
        grid: Vec<Vec<Mood>>,
    }

    assert_defaults_with_types(
        defaults,
        &[
            CREATE_MOOD,
            r#"CREATE TYPE "mood-enum2" AS ENUM('sad', 'ok');"#,
        ],
        &[
            r#""mood_enum" DEFAULT 'ok'::"mood_enum""#,
            r#""mood-enum2" DEFAULT 'ok'::"mood-enum2""#,
            r#""mood_enum" DEFAULT 'ha\ppy'::"mood_enum""#,
            r#""mood_enum" DEFAULT 'mo''''",\`}{od'::"mood_enum""#,
            r#""mood_enum" DEFAULT 'text''text"'::"mood_enum""#,
            r#""mood_enum"[] DEFAULT '{}'::"mood_enum"[]"#,
            r#""mood_enum"[] DEFAULT '{ok}'::"mood_enum"[]"#,
            r#""mood_enum"[] DEFAULT '{"ha\\ppy"}'::"mood_enum"[]"#,
            r#""mood_enum"[] DEFAULT '{mo`od}'::"mood_enum"[]"#,
            r#""mood_enum"[][] DEFAULT '{}'::"mood_enum"[]"#,
            r#""mood_enum"[][] DEFAULT '{{ok}}'::"mood_enum"[]"#,
        ],
    )
    .await;
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:1680, which Drizzle skips. Some of its
// texts for JSON with a backslash are not valid. Here Postgres reads them.
#[tokio::test]
async fn corner_cases() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(default = vec![vec![Mood::Quotes]])]
        quotes_grid: Vec<Vec<Mood>>,
        #[column(default = vec![vec![Mood::Braces]])]
        braces_grid: Vec<Vec<Mood>>,
        #[column(default = vec![Mood::Quotes])]
        quotes: Vec<Mood>,
        #[column(default = vec![Mood::Braces])]
        braces: Vec<Mood>,
        #[column(default = vec![texts(&[r#"mo''",\`}{od"#]), texts(&[r#"mo''",\`}{od"#])])]
        text_grid: Vec<Vec<String>>,
        #[column(default = texts(&[r#"mo''",\`}{od"#]))]
        text_array: Vec<String>,
        #[column(default = vec![vec![numeric("10.123"), numeric("123.10")]])]
        numeric_grid: Vec<Vec<Numeric>>,
        #[column(sql_type = "json[]", default = vec![json!({ "key": r#"mo",\`}{od"# })])]
        json_array: Vec<Json>,
        #[column(sql_type = "json[][]", default = vec![])]
        empty_json_grid: Vec<Vec<Json>>,
        #[column(sql_type = "json[][]", default = vec![vec![json!({ "key": "value" })]])]
        json_grid: Vec<Vec<Json>>,
        #[column(sql_type = "json[][]", default = vec![vec![json!({ "key": "val'ue" })]])]
        json_grid_with_quote: Vec<Vec<Json>>,
        #[column(sql_type = "json[][]", default = vec![vec![json!({ "key": r#"mo",\`}{od"# })]])]
        json_grid_with_backslash: Vec<Vec<Json>>,
        #[column(
            sql_type = "json",
            default = sql!("jsonb_build_object('chunkIndex', NULL, 'totalChunks', NULL)")
        )]
        json_expression: Json,
        #[column(default = vec![json!({ "key": "value" })])]
        jsonb_array: Vec<Json>,
        #[column(default = vec![json!({ "key": "val'ue" })])]
        jsonb_array_with_quote: Vec<Json>,
    }

    assert_defaults_with_types(
        defaults,
        &[CREATE_MOOD],
        &[
            r#""mood_enum"[][] DEFAULT '{{"text''text\""}}'::"mood_enum"[]"#,
            r#""mood_enum"[][] DEFAULT '{{"mo''''\",\\`}{od"}}'::"mood_enum"[]"#,
            r#""mood_enum"[] DEFAULT '{"text''text\""}'::"mood_enum"[]"#,
            r#""mood_enum"[] DEFAULT '{"mo''''\",\\`}{od"}'::"mood_enum"[]"#,
            r#"text[][] DEFAULT '{{"mo''''\",\\`}{od"},{"mo''''\",\\`}{od"}}'::text[]"#,
            r#"text[] DEFAULT '{"mo''''\",\\`}{od"}'::text[]"#,
            "numeric[][] DEFAULT '{{10.123,123.10}}'::numeric[]",
            r#"json[] DEFAULT '{"{\"key\":\"mo\\\",\\\\`}{od\"}"}'::json[]"#,
            "json[][] DEFAULT '{}'::json[]",
            r#"json[][] DEFAULT '{{"{\"key\":\"value\"}"}}'::json[]"#,
            r#"json[][] DEFAULT '{{"{\"key\":\"val''ue\"}"}}'::json[]"#,
            r#"json[][] DEFAULT '{{"{\"key\":\"mo\\\",\\\\`}{od\"}"}}'::json[]"#,
            "json DEFAULT jsonb_build_object('chunkIndex', NULL, 'totalChunks', NULL)",
            r#"jsonb[] DEFAULT '{"{\"key\":\"value\"}"}'::jsonb[]"#,
            r#"jsonb[] DEFAULT '{"{\"key\":\"val''ue\"}"}'::jsonb[]"#,
        ],
    )
    .await;
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:1190
#[tokio::test]
async fn uuid_and_uuid_arrays() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(default = ID)]
        one: Uuid,
        #[column(default = sql!("gen_random_uuid()"))]
        random: Uuid,
        #[column(default = vec![])]
        empty: Vec<Uuid>,
        #[column(default = vec![])]
        empty_grid: Vec<Vec<Uuid>>,
        #[column(default = vec![ID])]
        list: Vec<Uuid>,
        #[column(default = vec![vec![ID]])]
        grid: Vec<Vec<Uuid>>,
        #[column(default = sql!("'550e8400-e29b-41d4-a716-446655440001'"))]
        sql: Uuid,
    }

    assert_defaults(
        defaults,
        &[
            "uuid DEFAULT '550e8400-e29b-41d4-a716-446655440000'",
            "uuid DEFAULT gen_random_uuid()",
            "uuid[] DEFAULT '{}'::uuid[]",
            "uuid[][] DEFAULT '{}'::uuid[]",
            "uuid[] DEFAULT '{550e8400-e29b-41d4-a716-446655440000}'::uuid[]",
            "uuid[][] DEFAULT '{{550e8400-e29b-41d4-a716-446655440000}}'::uuid[]",
            "uuid DEFAULT '550e8400-e29b-41d4-a716-446655440001'",
        ],
    )
    .await;
}

// drizzle-kit/tests/postgres/pg-defaults.test.ts:1236. No Rust type reads a `bit`
// yet, so this holds for the migration only.
#[tokio::test]
async fn bit_and_bit_arrays() {
    #[derive(Table)]
    #[table(name = "table", ident = defaults)]
    struct Defaults {
        #[column(sql_type = "bit(3)", default = "101")]
        one: String,
        #[column(sql_type = "bit(3)", default = sql!("'101'"))]
        sql: String,
        #[column(sql_type = "bit(3)[]", default = vec![])]
        empty: Vec<String>,
        #[column(sql_type = "bit(3)[]", default = texts(&["101"]))]
        list: Vec<String>,
        #[column(sql_type = "bit(3)[][]", default = vec![])]
        empty_grid: Vec<Vec<String>>,
        #[column(sql_type = "bit(3)[][]", default = vec![texts(&["101"]), texts(&["101"])])]
        grid: Vec<Vec<String>>,
    }

    assert_defaults(
        defaults,
        &[
            "bit(3) DEFAULT '101'",
            "bit(3) DEFAULT '101'",
            "bit(3)[] DEFAULT '{}'::bit(3)[]",
            "bit(3)[] DEFAULT '{101}'::bit(3)[]",
            "bit(3)[][] DEFAULT '{}'::bit(3)[]",
            "bit(3)[][] DEFAULT '{{101},{101}}'::bit(3)[]",
        ],
    )
    .await;
}
