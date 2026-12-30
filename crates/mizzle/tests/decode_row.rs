//! The row side of value bridging, without a database: [`FromValue`] turns
//! one database value into a Rust value, and the `FromRow` impl that
//! `#[derive(Table)]` writes decodes a row into the struct by column index.
//!
//! Drizzle maps rows by position too: selects run in array mode and the
//! mapper reads field `i` from column `i`
//! (`drizzle-orm/src/pg-core/query-builders/select.ts:1204`).

mod common;

use common::{OrderId, OrderStatus};
use mizzle::{DatabaseRow, DecodeError, FromRow, FromValue, FromValueError, Table, ValueRef};

/// A row held in memory, standing in for a driver's row.
struct ValuesRow(Vec<ValueRef<'static>>);

impl DatabaseRow for ValuesRow {
    fn value(&self, index: usize) -> Result<ValueRef<'_>, FromValueError> {
        self.0
            .get(index)
            .copied()
            .ok_or_else(|| FromValueError::Invalid(format!("no column {index}")))
    }
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "shop", name = "orders")]
struct Order {
    #[column(primary_key)]
    id: OrderId,
    status: OrderStatus,
    #[column(name = "total")]
    total_cents: i64,
    note: Option<String>,
}

#[test]
fn from_value_reads_the_matching_variant() {
    assert_eq!(bool::from_value(ValueRef::Bool(true)), Ok(true));
    assert_eq!(i16::from_value(ValueRef::I16(-2)), Ok(-2));
    assert_eq!(i32::from_value(ValueRef::I32(7)), Ok(7));
    assert_eq!(i64::from_value(ValueRef::I64(1 << 40)), Ok(1 << 40));
    assert_eq!(f32::from_value(ValueRef::F32(1.5)), Ok(1.5));
    assert_eq!(f64::from_value(ValueRef::F64(-0.25)), Ok(-0.25));
    assert_eq!(
        String::from_value(ValueRef::Text("John")),
        Ok("John".to_owned())
    );
}

#[test]
fn a_value_ref_names_its_postgres_type() {
    assert_eq!(ValueRef::I64(1).type_name(), "bigint");
    assert_eq!(ValueRef::Text("a").type_name(), "text");
    assert_eq!(ValueRef::Null.type_name(), "NULL");
}

#[test]
fn option_reads_null_as_none() {
    assert_eq!(Option::<i64>::from_value(ValueRef::Null), Ok(None));
    assert_eq!(Option::<i64>::from_value(ValueRef::I64(3)), Ok(Some(3)));
}

#[test]
fn null_into_a_non_option_is_an_error() {
    assert_eq!(
        i64::from_value(ValueRef::Null),
        Err(FromValueError::UnexpectedNull)
    );
}

#[test]
fn a_wrong_type_names_both_postgres_types() {
    let error = i64::from_value(ValueRef::I32(1)).unwrap_err();
    assert_eq!(
        error,
        FromValueError::WrongType {
            expected: "bigint",
            found: "integer"
        }
    );
    assert_eq!(error.to_string(), "expected bigint, found integer");
}

#[test]
fn newtypes_and_enums_decode_through_their_derived_impls() {
    assert_eq!(OrderId::from_value(ValueRef::I64(9)), Ok(OrderId(9)));
    assert_eq!(
        OrderStatus::from_value(ValueRef::Text("shipped")),
        Ok(OrderStatus::Shipped)
    );
    assert_eq!(
        OrderStatus::from_value(ValueRef::Text("lost")),
        Err(FromValueError::Invalid(
            "`OrderStatus` has no label `lost`".to_owned()
        ))
    );
}

#[test]
fn the_table_row_is_the_derived_struct() {
    fn row_of<T: Table<Row = Order>>(_table: T) {}
    row_of(orders);
}

#[test]
fn derived_from_row_reads_fields_by_column_index() {
    let row = ValuesRow(vec![
        ValueRef::I64(1),
        ValueRef::Text("placed"),
        ValueRef::I64(1500),
        ValueRef::Null,
    ]);
    assert_eq!(
        Order::from_row(&row),
        Ok(Order {
            id: OrderId(1),
            status: OrderStatus::Placed,
            total_cents: 1500,
            note: None,
        })
    );
}

#[test]
fn a_decode_error_names_the_sql_column() {
    let row = ValuesRow(vec![
        ValueRef::I64(1),
        ValueRef::Text("placed"),
        ValueRef::I32(1500),
        ValueRef::Text("gift"),
    ]);
    let error: DecodeError = Order::from_row(&row).unwrap_err();
    assert_eq!(error.column(), "total");
    assert_eq!(
        error.reason(),
        &FromValueError::WrongType {
            expected: "bigint",
            found: "integer"
        }
    );
    assert_eq!(
        error.to_string(),
        "cannot decode column `total`: expected bigint, found integer"
    );
}

#[test]
fn a_tuple_of_values_reads_one_column_per_element() {
    let row = ValuesRow(vec![
        ValueRef::I64(1),
        ValueRef::Null,
        ValueRef::Text("placed"),
    ]);

    assert_eq!(
        <(OrderId, Option<String>, OrderStatus)>::from_row(&row),
        Ok((OrderId(1), None, OrderStatus::Placed))
    );
    assert_eq!(<(i64,)>::from_row(&row), Ok((1,)));
}

/// A row that also knows its column names, as a driver's row does.
struct NamedRow(Vec<(&'static str, ValueRef<'static>)>);

impl DatabaseRow for NamedRow {
    fn value(&self, index: usize) -> Result<ValueRef<'_>, FromValueError> {
        self.0
            .get(index)
            .map(|(_, value)| *value)
            .ok_or_else(|| FromValueError::Invalid(format!("no column {index}")))
    }

    fn column_name(&self, index: usize) -> &str {
        self.0.get(index).map_or("", |(name, _)| name)
    }
}

#[test]
fn a_tuple_decode_error_names_the_column_the_row_reports() {
    let row = NamedRow(vec![
        ("id", ValueRef::I64(1)),
        ("total", ValueRef::I32(1500)),
    ]);

    let error = <(i64, i64)>::from_row(&row).unwrap_err();

    assert_eq!(error.column(), "total");
    assert_eq!(
        error.to_string(),
        "cannot decode column `total`: expected bigint, found integer"
    );
}
