//! `#[derive(IntoValue, FromValue)]` on a newtype and on an enum stored as
//! its label. What the derives refuse is tested in `mizzle-macros` and
//! in `compile_fail/`.

use mizzle::Select;
use mizzle::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, IntoValue, FromValue)]
struct OrderId(i64);

#[derive(Debug, Clone, PartialEq, IntoValue, FromValue)]
struct Email {
    address: String,
}

#[derive(Debug, Clone, Copy, PartialEq, IntoValue, FromValue)]
enum TicketStatus {
    Open,
    InReview,
    #[mizzle(label = "wont-fix")]
    Rejected,
}

const LABELS: [(TicketStatus, &str); 3] = [
    (TicketStatus::Open, "open"),
    (TicketStatus::InReview, "in_review"),
    (TicketStatus::Rejected, "wont-fix"),
];

fn wrong_type(expected: &'static str, found: &'static str) -> FromValueError {
    FromValueError::WrongType { expected, found }
}

#[test]
fn a_newtype_is_stored_as_its_inner_type() {
    assert_eq!(OrderId(7).into_value(), Value::I64(7));
    assert_eq!(OrderId::from_value(ValueRef::I64(7)), Ok(OrderId(7)));
}

#[test]
fn as_text_is_the_text_that_into_value_stores() {
    let john = Email {
        address: "john@example.com".to_owned(),
    };
    assert_eq!(john.as_text(), Some("john@example.com"));
    assert_eq!(Some(john).as_text(), Some("john@example.com"));
    assert_eq!(None::<Email>.as_text(), None);
    assert_eq!(OrderId(7).as_text(), None);
    for (status, label) in LABELS {
        assert_eq!(status.as_text(), Some(label));
    }
}

#[test]
fn a_newtype_reports_the_errors_of_its_inner_type() {
    assert_eq!(
        OrderId::from_value(ValueRef::I32(7)),
        Err(wrong_type("bigint", "integer"))
    );
    assert_eq!(
        OrderId::from_value(ValueRef::Null),
        Err(FromValueError::UnexpectedNull)
    );
}

#[test]
fn a_struct_with_one_named_field_is_a_newtype() {
    let john = Email {
        address: "john@example.com".to_owned(),
    };
    let text = "john@example.com";
    assert_eq!(john.clone().into_value(), Value::Text(text.to_owned()));
    assert_eq!(Email::from_value(ValueRef::Text(text)), Ok(john));
}

#[test]
fn a_newtype_wraps_any_type_that_is_a_value() {
    #[derive(Debug, PartialEq, IntoValue, FromValue)]
    struct ParentId(Option<OrderId>);

    #[derive(Debug, PartialEq, IntoValue, FromValue)]
    struct Digest(Vec<u8>);

    assert_eq!(ParentId(Some(OrderId(7))).into_value(), Value::I64(7));
    assert_eq!(ParentId(None).into_value(), Value::Null);
    assert_eq!(ParentId::from_value(ValueRef::Null), Ok(ParentId(None)));
    assert_eq!(Digest(vec![1, 2]).into_value(), Value::Bytes(vec![1, 2]));
    assert_eq!(
        Digest::from_value(ValueRef::Bytes(&[1, 2])),
        Ok(Digest(vec![1, 2]))
    );
}

#[test]
fn an_enum_is_stored_as_its_label() {
    for (status, label) in LABELS {
        assert_eq!(status.into_value(), Value::Text(label.to_owned()));
        assert_eq!(TicketStatus::from_value(ValueRef::Text(label)), Ok(status));
    }
}

#[test]
fn a_label_the_enum_lacks_is_an_error() {
    // The variant's own name is not a label once `label` replaces it.
    for label in ["closed", "Open", "rejected", ""] {
        assert_eq!(
            TicketStatus::from_value(ValueRef::Text(label)),
            Err(FromValueError::Invalid(format!(
                "`TicketStatus` has no label `{label}`"
            )))
        );
    }
}

#[test]
fn an_enum_reads_only_text() {
    assert_eq!(
        TicketStatus::from_value(ValueRef::I32(1)),
        Err(wrong_type("text", "integer"))
    );
    assert_eq!(
        TicketStatus::from_value(ValueRef::Null),
        Err(FromValueError::UnexpectedNull)
    );
    assert_eq!(Option::<TicketStatus>::from_value(ValueRef::Null), Ok(None));
}

#[test]
fn each_derive_works_without_the_other() {
    #[derive(Debug, PartialEq, IntoValue)]
    struct Percent(i32);

    impl FromValue for Percent {
        type Nullable = Option<Self>;

        fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
            match i32::from_value(value)? {
                percent @ 0..=100 => Ok(Percent(percent)),
                other => Err(FromValueError::Invalid(format!("{other} is over 100%"))),
            }
        }
    }

    assert_eq!(Percent(5).into_value(), Value::I32(5));
    assert_eq!(
        Percent::from_value(ValueRef::I32(101)),
        Err(FromValueError::Invalid("101 is over 100%".to_owned()))
    );
}

#[derive(Debug, Clone, Copy, PartialEq, IntoValue, FromValue)]
enum Role {
    Admin,
    User,
    Guest,
}

#[derive(Table)]
#[table(name = "table", ident = role_table)]
struct RoleRow {
    r#enum: Option<Role>,
}

#[derive(Table)]
#[table(schema = "my_schema", name = "table", ident = schema_role_table)]
struct SchemaRoleRow {
    r#enum: Option<Role>,
}

// drizzle-orm/type-tests/pg/tables.ts:904 and :922
#[test]
fn a_nullable_enum_column_selects_as_an_option_of_the_enum() {
    fn role_of(row: RoleRow) -> Option<Role> {
        row.r#enum
    }
    fn schema_role_of(row: SchemaRoleRow) -> Option<Role> {
        row.r#enum
    }
    fn rows_convert<T: Table, V>(_query: Select<T>, _convert: fn(T::Row) -> V) {}

    rows_convert(select(()).from(role_table), role_of);
    rows_convert(select(()).from(schema_role_table), schema_role_of);
}

#[test]
fn an_enum_column_compares_with_its_labels() {
    let roles = [Role::Admin, Role::User, Role::Guest].map(Some);
    let (sql, params) = select(())
        .from(role_table)
        .where_(in_array(role_table.r#enum, roles))
        .to_sql();
    assert_eq!(
        sql,
        r#"select "enum" from "table" where "table"."enum" in ($1, $2, $3)"#
    );
    assert_eq!(
        params,
        ["admin", "user", "guest"].map(|label| Value::Text(label.to_owned()))
    );
}

/// Tables with the local names that the code of the derives would otherwise use. Rust reads
/// such a name in a pattern as the constant.
#[expect(dead_code, reason = "only the names of the table values matter")]
mod beside_tables_with_common_names {
    use mizzle::prelude::*;

    macro_rules! tables {
        ($($name:literal, $row:ident;)*) => {
            $(
                #[derive(Table)]
                #[table(name = $name)]
                struct $row {}
            )*
        };
    }
    tables! {
        "inner", Inner;
        "label", Label;
        "other", Other;
        "value", Row;
    }

    #[derive(Debug, PartialEq, IntoValue, FromValue)]
    pub struct OrderId(pub i64);

    #[derive(Debug, PartialEq, IntoValue, FromValue)]
    pub enum OrderStatus {
        Placed,
    }
}

#[test]
fn a_type_can_stand_beside_a_table_with_a_common_name() {
    use beside_tables_with_common_names::{OrderId, OrderStatus};

    assert_eq!(OrderId::from_value(ValueRef::I64(7)), Ok(OrderId(7)));
    assert_eq!(
        OrderStatus::from_value(ValueRef::Text("placed")),
        Ok(OrderStatus::Placed)
    );
}
