//! The Postgres type of each column and whether it is `not null`, which a
//! migration needs. The types of the optional features are tested on Postgres,
//! in `column_sql_type.rs` of `mizzle-postgres`.

use mizzle::prelude::*;
use mizzle::{Interval, Line, Numeric, Point, SqlType, TimeTz};

/// The type of every column, as `create table` writes it. `None` for a column
/// whose type is not known.
fn sql_types<T: Table>(_table: T) -> Vec<Option<String>> {
    T::COLUMNS
        .iter()
        .map(|column| column.sql_type.map(|sql_type| sql_type.to_string()))
        .collect()
}

fn not_null<T: Table>(_table: T) -> Vec<bool> {
    T::COLUMNS.iter().map(|column| column.not_null).collect()
}

fn some(names: &[&str]) -> Vec<Option<String>> {
    names.iter().map(|name| Some((*name).to_owned())).collect()
}

#[test]
fn the_rust_type_gives_the_sql_type() {
    #[derive(Table)]
    #[table(name = "samples")]
    struct Sample {
        flag: bool,
        small: i16,
        int: i32,
        big: i64,
        single: f32,
        double: f64,
        text: String,
        bytes: Vec<u8>,
        amount: Numeric,
        duration: Interval,
        opens: TimeTz,
        point: Point,
        line: Line,
    }

    assert_eq!(
        sql_types(samples),
        some(&[
            "boolean",
            "smallint",
            "integer",
            "bigint",
            "real",
            "double precision",
            "text",
            "bytea",
            "numeric",
            "interval",
            "time with time zone",
            "point",
            "line",
        ])
    );
}

#[test]
fn a_vec_is_an_array_of_the_type_of_its_elements() {
    #[derive(Table)]
    #[table(name = "samples")]
    struct Sample {
        tags: Vec<String>,
        grid: Vec<Vec<i32>>,
        holes: Option<Vec<Option<i64>>>,
        files: Vec<Vec<u8>>,
    }

    assert_eq!(
        sql_types(samples),
        some(&["text[]", "integer[][]", "bigint[]", "bytea[]"])
    );
    let grid = <SampleTable>::COLUMNS[1].sql_type.unwrap();
    assert_eq!((grid.name, grid.dimensions), ("integer", 2));
}

#[derive(Clone, IntoValue, FromValue)]
struct OrderId(i64);

#[derive(Clone, IntoValue, FromValue)]
enum OrderStatus {
    Placed,
}

#[derive(Clone, IntoValue, FromValue)]
struct ParentId(Option<OrderId>);

#[test]
fn a_derived_type_has_the_type_it_is_stored_as() {
    #[derive(Table)]
    #[table(name = "orders")]
    struct Order {
        id: OrderId,
        status: OrderStatus,
        parent_id: ParentId,
        history: Vec<OrderStatus>,
    }

    assert_eq!(
        sql_types(orders),
        some(&["bigint", "text", "bigint", "text[]"])
    );
    assert_eq!(not_null(orders), [true, true, false, true]);
}

#[test]
fn a_column_is_not_null_unless_it_is_an_option() {
    #[derive(Table)]
    #[table(name = "samples")]
    struct Sample {
        // Postgres makes every primary key `not null`.
        #[column(primary_key)]
        id: Option<i64>,
        name: String,
        note: Option<String>,
        scores: Vec<Option<i32>>,
        // And every serial.
        #[column(sql_type = "serial")]
        number: Option<i32>,
    }

    assert_eq!(not_null(samples), [true, true, false, true, true]);
}

/// A type with hand-written impls, stored as text.
macro_rules! text_type {
    ($name:ident, $($sql_type:tt)*) => {
        #[derive(Clone)]
        struct $name(String);

        impl IntoValue for $name {
            $($sql_type)*

            fn into_value(self) -> Value {
                Value::Text(self.0)
            }
        }

        impl FromValue for $name {
            type Nullable = Option<Self>;

            fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
                String::from_value(value).map(Self)
            }
        }
    };
}

// drizzle-orm/type-tests/pg/tables.ts:462, :467 and :472
#[test]
fn a_hand_written_type_can_name_its_sql_type() {
    text_type! { Email, const SQL_TYPE: Option<SqlType> = Some(SqlType::new("text")); }

    #[derive(Table)]
    #[table(name = "users")]
    struct User {
        email: Email,
        old_emails: Option<Vec<Email>>,
        #[column(sql_type = "varchar(10)")]
        short_email: Email,
    }

    assert_eq!(sql_types(users), some(&["text", "text[]", "varchar(10)"]));
    assert_eq!(not_null(users), [true, false, true]);
}

// drizzle-orm/type-tests/pg/tables.ts:431, :436 and :441
#[test]
fn a_hand_written_type_without_a_sql_type_needs_the_attribute() {
    text_type! { Code, }

    #[derive(Table)]
    #[table(name = "countries")]
    struct Country {
        #[column(sql_type = "varchar(10)")]
        code: Code,
        other_code: Code,
        all_codes: Vec<Code>,
    }

    assert_eq!(
        sql_types(countries),
        [Some("varchar(10)".to_owned()), None, None]
    );
}

#[test]
fn the_attribute_replaces_the_type_of_the_field() {
    #[derive(Table)]
    #[table(name = "samples")]
    struct Sample {
        #[column(sql_type = "serial")]
        id: i32,
        #[column(sql_type = "varchar(10)[]")]
        tags: Vec<String>,
        // Postgres ignores the length of an array.
        #[column(sql_type = "integer[3][3]")]
        grid: Option<Vec<Vec<i32>>>,
    }

    assert_eq!(
        sql_types(samples),
        some(&["serial", "varchar(10)[]", "integer[][]"])
    );
    assert_eq!(not_null(samples), [true, true, false]);
}

#[test]
#[expect(dead_code, reason = "only the columns are used, rows are never read")]
fn a_view_and_a_subquery_have_no_sql_types() {
    #[derive(Table)]
    #[table(view, name = "totals")]
    struct Total {
        cents: i64,
    }

    #[derive(Table)]
    #[table(subquery, name = "counts")]
    struct Count {
        orders: i64,
    }

    assert_eq!(sql_types(totals), [None]);
    assert_eq!(not_null(totals), [false]);
    assert_eq!(sql_types(counts), [None]);
}
