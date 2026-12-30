//! SQL literals: a [`Value`] written into the SQL text, for
//! [`Expr::inline_params`](crate::Expr::inline_params) and, by
//! [`default_literal`], for the definition of a column.
//!
//! A literal in a query must mean what the parameter means, whatever the settings
//! of the session, so:
//!
//! - Every value except a number, a boolean and `null` is a quoted string, and
//!   [`push_quoted`] is the only place that writes the quotes.
//! - A type whose text could be read as another type gets a cast: `'0.1'::real`.
//! - A text, JSON and an array have no cast. Postgres takes the type from the
//!   SQL around them, as it does for a parameter.
//! - A negative number is quoted too. Bare, `-` before it would start a
//!   comment (`--5`), and `-32768::smallint` is out of range.

use core::fmt::Write as _;

use crate::{Interval, Line, Point, TimeTz, Value};

/// Appends `value` as a literal.
pub(crate) fn push_literal(sql: &mut String, value: &Value) {
    match value {
        Value::Null => sql.push_str("null"),
        Value::Bool(_) | Value::I16(0..) | Value::I32(0..) | Value::I64(0..) => {
            sql.push_str(&input_text(value));
        }
        _ => {
            push_quoted(sql, &input_text(value));
            if let Some(type_name) = cast_type(value) {
                sql.push_str("::");
                sql.push_str(type_name);
            }
        }
    }
}

/// `value` as the default or the expression of a column in a migration, as Drizzle
/// writes it.
///
/// It is shorter than the literal of a query, because the column gives the type
/// and nothing stands before the value: it has no cast, and a negative number is
/// bare. A backslash stays as it is, so the migration has to run with
/// `standard_conforming_strings` on, the default of Postgres.
pub(crate) fn default_literal(value: &Value) -> String {
    let text = input_text(value);
    match value {
        Value::Null => "null".to_owned(),
        Value::Bool(_) | Value::I16(_) | Value::I32(_) | Value::I64(_) => text,
        Value::F32(number) if number.is_finite() => text,
        Value::F64(number) if number.is_finite() => text,
        _ => format!("'{}'", text.replace('\'', "''")),
    }
}

/// Appends `text` as a quoted string, as libpq's `PQescapeLiteral` does. With a
/// backslash in it the string is ` E'..'`, which reads the same whether
/// `standard_conforming_strings` is on or off. The space keeps the `E` apart
/// from a word before it.
fn push_quoted(sql: &mut String, text: &str) {
    let text = text.replace('\'', "''");
    if text.contains('\\') {
        sql.push_str(" E'");
        sql.push_str(&text.replace('\\', r"\\"));
    } else {
        sql.push('\'');
        sql.push_str(&text);
    }
    sql.push('\'');
}

/// The type that a quoted value is cast to, or `None` when Postgres takes it
/// from the SQL around the value.
fn cast_type(value: &Value) -> Option<&'static str> {
    match value {
        Value::I16(_) => Some("smallint"),
        Value::I32(_) => Some("integer"),
        Value::I64(_) => Some("bigint"),
        Value::F32(_) => Some("real"),
        Value::F64(_) => Some("double precision"),
        Value::TimestampTz(_) => Some("timestamptz"),
        Value::Timestamp(_) => Some("timestamp"),
        Value::Date(_) => Some("date"),
        Value::Time(_) => Some("time"),
        Value::TimeTz(_) => Some("timetz"),
        Value::Interval(_) => Some("interval"),
        Value::Uuid(_) => Some("uuid"),
        Value::Numeric(_) => Some("numeric"),
        Value::Bytes(_) => Some("bytea"),
        Value::Point(_) => Some("point"),
        Value::Line(_) => Some("line"),
        Value::Null
        | Value::Bool(_)
        | Value::Text(_)
        | Value::Json(_)
        | Value::Array(_)
        | Value::Placeholder(_) => None,
    }
}

/// The text that Postgres reads as `value`, before any quotes.
fn input_text(value: &Value) -> String {
    match value {
        Value::Null => "NULL".to_owned(),
        Value::Bool(value) => value.to_string(),
        Value::I16(value) => value.to_string(),
        Value::I32(value) => value.to_string(),
        Value::I64(value) => value.to_string(),
        // The shortest decimal that reads back as the same float, `NaN` or `inf`.
        Value::F32(value) => value.to_string(),
        Value::F64(value) => value.to_string(),
        Value::Text(text) | Value::Json(text) => text.clone(),
        Value::TimestampTz(micros) => timestamp_text(*micros, "+00"),
        Value::Timestamp(micros) => timestamp_text(*micros, ""),
        Value::Date(days) => date_text(*days),
        Value::Time(micros) => clock_text(*micros),
        Value::TimeTz(time) => time_tz_text(*time),
        Value::Interval(interval) => interval_text(*interval),
        Value::Uuid(bytes) => uuid_text(bytes),
        Value::Numeric(numeric) => numeric.as_str().to_owned(),
        Value::Bytes(bytes) => format!(r"\x{}", hex(bytes)),
        Value::Point(Point { x, y }) => format!("({x},{y})"),
        Value::Line(Line { a, b, c }) => format!("{{{a},{b},{c}}}"),
        Value::Array(elements) => array_text(elements),
        // Never reached: a placeholder stays a parameter.
        Value::Placeholder(_) => String::new(),
    }
}

/// `{a,"b c",NULL}`, with one more pair of braces per dimension, as Postgres
/// prints an array. Without any element it is `{}`, whatever the dimensions.
fn array_text(elements: &[Value]) -> String {
    if elements.iter().all(is_empty_array) {
        return "{}".to_owned();
    }
    let elements: Vec<String> = elements
        .iter()
        .map(|element| match element {
            Value::Null | Value::Array(_) => input_text(element),
            Value::Bool(true) => "t".to_owned(),
            Value::Bool(false) => "f".to_owned(),
            _ => array_element_text(input_text(element)),
        })
        .collect();
    format!("{{{}}}", elements.join(","))
}

fn is_empty_array(value: &Value) -> bool {
    matches!(value, Value::Array(elements) if elements.iter().all(is_empty_array))
}

/// The element in double quotes if Postgres would read it as something else
/// without them: an empty text, a space, a character of the array itself, or the
/// word `null`.
fn array_element_text(text: String) -> String {
    let is_special = |c: char| c.is_whitespace() || matches!(c, '{' | '}' | ',' | '"' | '\\');
    if !text.is_empty() && !text.contains(is_special) && !text.eq_ignore_ascii_case("null") {
        return text;
    }
    format!("\"{}\"", text.replace('\\', r"\\").replace('"', "\\\""))
}

const MICROS_PER_SECOND: i64 = 1_000_000;
const MICROS_PER_DAY: i64 = 86_400_000_000;

/// `2026-12-23 10:30:00`, then `zone`, from microseconds since 2000-01-01.
fn timestamp_text(micros: i64, zone: &str) -> String {
    match micros {
        i64::MAX => return "infinity".to_owned(),
        i64::MIN => return "-infinity".to_owned(),
        _ => {}
    }
    let (date, era) = date_and_era(micros.div_euclid(MICROS_PER_DAY));
    let clock = clock_text(micros.rem_euclid(MICROS_PER_DAY));
    format!("{date} {clock}{zone}{era}")
}

/// `2026-12-23`, from days since 2000-01-01.
fn date_text(days: i32) -> String {
    match days {
        i32::MAX => "infinity".to_owned(),
        i32::MIN => "-infinity".to_owned(),
        _ => {
            let (date, era) = date_and_era(i64::from(days));
            date + era
        }
    }
}

/// The date `days` after 2000-01-01, and ` BC` for a year before 1. Postgres
/// reads a year of four digits first, whatever `DateStyle` says.
///
/// This is Howard Hinnant's `civil_from_days`
/// (<https://howardhinnant.github.io/date_algorithms.html>). Its years start on
/// 1 March, so a leap day is the last day of a year, and its eras are the 400
/// years after which the calendar repeats.
fn date_and_era(days: i64) -> (String, &'static str) {
    const DAYS_PER_ERA: i64 = 146_097;
    /// From 0000-03-01 to 2000-01-01.
    const POSTGRES_EPOCH: i64 = 730_425;

    let days = days + POSTGRES_EPOCH;
    let era = days.div_euclid(DAYS_PER_ERA);
    let day_of_era = days.rem_euclid(DAYS_PER_ERA);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let months_since_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * months_since_march + 2) / 5 + 1;

    let mut year = era * 400 + year_of_era;
    let mut month = months_since_march + 3;
    if month > 12 {
        month -= 12;
        year += 1;
    }
    if year > 0 {
        (format!("{year:04}-{month:02}-{day:02}"), "")
    } else {
        // The year before 1 is 1 BC.
        (format!("{:04}-{month:02}-{day:02}", 1 - year), " BC")
    }
}

/// `10:30:00`, `10:30:00.5` or `-10:30:00`. The hours can have more digits,
/// in an interval. Postgres refuses a negative time of day, also as a parameter.
fn clock_text(micros: i64) -> String {
    let sign = if micros < 0 { "-" } else { "" };
    let seconds = (micros / MICROS_PER_SECOND).abs();
    let fraction = (micros % MICROS_PER_SECOND).abs();
    let mut text = format!(
        "{sign}{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    );
    if fraction > 0 {
        // Writing to a `String` cannot fail.
        let _ = write!(text, ".{fraction:06}");
        text.truncate(text.trim_end_matches('0').len());
    }
    text
}

/// [`clock_text`] with a sign in every case: `+10:30:00` or `-10:30:00`.
fn signed_clock_text(micros: i64) -> String {
    let plus = if micros < 0 { "" } else { "+" };
    format!("{plus}{}", clock_text(micros))
}

/// `10:30:00+05:30:00`.
fn time_tz_text(time: TimeTz) -> String {
    let clock = clock_text(time.microseconds);
    let offset = signed_clock_text(i64::from(time.offset_seconds) * MICROS_PER_SECOND);
    clock + &offset
}

/// `+1 mons -2 days +03:00:00`. Each part has a sign, because with the
/// `IntervalStyle` `sql_standard` a single `-` in front counts for all parts.
/// Postgres refuses more than `i32::MAX` hours, 245 000 years.
fn interval_text(interval: Interval) -> String {
    let Interval {
        months,
        days,
        microseconds,
    } = interval;
    match (months, days, microseconds) {
        (i32::MAX, i32::MAX, i64::MAX) => return "infinity".to_owned(),
        (i32::MIN, i32::MIN, i64::MIN) => return "-infinity".to_owned(),
        _ => {}
    }
    let clock = signed_clock_text(microseconds);
    format!("{months:+} mons {days:+} days {clock}")
}

/// `a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a01`.
fn uuid_text(bytes: &[u8; 16]) -> String {
    let groups = [
        &bytes[..4],
        &bytes[4..6],
        &bytes[6..8],
        &bytes[8..10],
        &bytes[10..],
    ];
    groups.map(hex).join("-")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
