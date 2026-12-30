//! `#[derive(Table)]` on existing structs: the table value, its typed
//! columns and the table metadata.

use mizzle::{Column, Table};

/// An rct-shaped domain module: private fields, getters named like the
/// fields, a newtype id. The derive must compile next to the getters
/// (fixed point 1: an associated `const id` here would fail with E0592).
#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod domain {
    use mizzle::{FromValue, IntoValue, Table};

    #[derive(Debug, Clone, Copy, PartialEq, Eq, IntoValue, FromValue)]
    pub struct OrderId(i64);

    #[derive(Table)]
    #[table(schema = "orders", name = "orders")]
    pub struct Order {
        #[column(primary_key)]
        id: OrderId,
        customer_id: i64,
        #[column(name = "total")]
        total_cents: i64,
        note: Option<String>,
    }

    impl Order {
        pub fn id(&self) -> OrderId {
            self.id
        }

        pub fn customer_id(&self) -> i64 {
            self.customer_id
        }

        pub fn total_cents(&self) -> i64 {
            self.total_cents
        }

        pub fn note(&self) -> Option<&str> {
            self.note.as_deref()
        }
    }

    #[derive(Table)]
    #[table(name = "order-lines", ident = order_lines)]
    pub struct Line {
        r#type: String,
    }
}

use domain::{LineTable, OrderId, OrderTable, order_lines, orders};

#[test]
fn table_value_has_sql_name_and_schema() {
    assert_eq!(<OrderTable>::NAME, "orders");
    assert_eq!(<OrderTable>::SCHEMA, Some("orders"));
}

#[test]
fn table_without_schema_has_none() {
    assert_eq!(<LineTable>::SCHEMA, None);
    assert_eq!(<LineTable>::NAME, "order-lines");
}

/// Drizzle's `getUsersTable(schemaName)`: the same table in several schemas.
macro_rules! users_table_in {
    ($schema:literal, $struct:ident, $ident:ident) => {
        #[derive(Table)]
        #[table(schema = $schema, name = "users", ident = $ident)]
        struct $struct {
            id: i32,
            name: String,
        }
    };
}

users_table_in!("id1", User1, users1);
users_table_in!("id2", User2, users2);

// drizzle-orm/type-tests/pg/tables.ts:539 and :542
#[test]
fn a_macro_puts_the_same_table_into_two_schemas() {
    fn schema_of<T: Table>(_table: T) -> Option<&'static str> {
        T::SCHEMA
    }
    assert_eq!(schema_of(users1), Some("id1"));
    assert_eq!(schema_of(users2), Some("id2"));
}

// drizzle-orm/type-tests/pg/tables.ts:791 and :792
#[test]
fn columns_are_typed_by_table_and_field_type() {
    let id: Column<OrderTable, OrderId> = orders.id;
    let customer_id: Column<OrderTable, i64> = orders.customer_id;
    let note: Column<OrderTable, Option<String>> = orders.note;

    assert_eq!(id.name(), "id");
    assert_eq!(customer_id.name(), "customer_id");
    assert_eq!(note.name(), "note");
}

#[test]
fn column_name_attribute_overrides_field_name() {
    assert_eq!(orders.total_cents.name(), "total");
}

#[test]
fn raw_identifier_field_gives_plain_column_name() {
    assert_eq!(order_lines.r#type.name(), "type");
}

#[test]
fn columns_are_listed_in_field_order_with_primary_key() {
    let columns: Vec<_> = <OrderTable>::COLUMNS
        .iter()
        .map(|column| (column.name, column.primary_key))
        .collect();
    assert_eq!(
        columns,
        [
            ("id", true),
            ("customer_id", false),
            ("total", false),
            ("note", false),
        ]
    );
}

#[test]
fn table_value_and_columns_are_copy() {
    let table = orders;
    let first = table.id;
    let second = table.id;
    assert_eq!(first.name(), second.name());
}

#[test]
fn debug_output_names_table_and_column() {
    assert_eq!(
        format!("{:?}", orders.id),
        r#"Column { table: "orders", name: "id" }"#
    );
}
