//! The derives and `sql!` write code into the caller's module, beside the caller's own
//! structs and table values. A name of the caller must not change what that code means:
//! a type parameter hides a struct of its name, and Rust reads `let sql = ..` beside a
//! constant `sql` as a comparison with it.

#![expect(dead_code, reason = "most rows are never built")]

mod row_type;

use mizzle::prelude::*;
use mizzle::{MaterializedView, Schema};
use row_type::assert_row;

/// A value type and rows with the name of a type parameter.
#[derive(Debug, Clone, PartialEq, IntoValue, FromValue)]
struct A(i64);

#[derive(Table)]
#[table(name = "bills")]
struct B {
    a: A,
    #[column(default = A(1))]
    b: A,
    #[column(generated = sql!("{} + 1", bills.a))]
    s: A,
}

#[derive(Table)]
#[table(view, name = "bill_view")]
struct S {
    a: A,
}

#[derive(Table)]
#[table(subquery, name = "bill_rows")]
struct I {
    a: A,
}

/// Table values with the name of a local variable or a parameter.
macro_rules! tables {
    ($($name:ident $row:ident),+) => {
        $(
            #[derive(Table)]
            #[table(name = "numbers", ident = $name)]
            struct $row {
                id: i32,
            }
        )+
    };
}

tables!(
    row Row, f Formatted, sql Text, cells Cells, value Number, expr Expression, label Label,
    other Other, inner Inner, text Texts
);

#[derive(Debug, Clone, PartialEq, IntoValue, FromValue)]
enum Status {
    Placed,
}

#[derive(Placeholders)]
struct ById {
    id: i32,
}

#[test]
fn a_struct_can_have_the_name_of_a_type_parameter() {
    assert_row::<B, _, _, _>(&select(()).from(bills));
    let (query, params) = select((bills.a,))
        .from(bills)
        .where_(eq(bills.a, A(7)))
        .to_sql();
    assert_eq!(query, r#"select "a" from "bills" where "bills"."a" = $1"#);
    assert_eq!(params, [Value::I64(7)]);

    let bill = B {
        a: A(1),
        b: A(2),
        s: A(3),
    };
    let (_, params) = insert(bills).values(&bill).to_sql();
    assert_eq!(params, [Value::I64(1), Value::I64(2)]);

    let rows = select((bills.a,)).from(bills);
    assert_row::<I, _, _, _>(&select(()).from(rows.clone().as_(bill_rows)));
    let schema = Schema::new().view(MaterializedView::new(bill_view, rows));
    assert_eq!(schema.views()[0].definition, r#"select "a" from "bills""#);
}

#[test]
fn a_table_value_can_have_the_name_of_a_local_variable() {
    assert_eq!(
        format!("{cells:?}"),
        r#"CellsTable { id: Column { table: "numbers", name: "id" } }"#
    );

    let by_id = ById::placeholders();
    let (query, _) = select((sql!(i32, "{} + {}", expr.id, 1), expr))
        .from(expr)
        .where_(eq(expr.id, by_id.id))
        .to_sql();
    assert_eq!(
        query,
        r#"select "id" + $1, "id" from "numbers" where "numbers"."id" = $2"#
    );
    assert_eq!(
        Status::Placed.into_value(),
        Value::Text("placed".to_owned())
    );
}
