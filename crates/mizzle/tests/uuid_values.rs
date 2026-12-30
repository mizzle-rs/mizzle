//! UUID values without a database: a `uuid::Uuid` becomes `Value::Uuid`,
//! its 16 bytes in Postgres's binary form, and reads back from
//! `ValueRef::Uuid`.
#![cfg(feature = "uuid")]

use mizzle::prelude::*;
use mizzle::{FromValue, FromValueError, IntoValue, ValueRef};
use uuid::Uuid;

const ORDER_ID: Uuid = Uuid::from_u128(0x67e5_5044_10b1_426f_9247_bb68_0e5f_e0c8);

const ORDER_ID_BYTES: [u8; 16] = [
    0x67, 0xe5, 0x50, 0x44, 0x10, 0xb1, 0x42, 0x6f, 0x92, 0x47, 0xbb, 0x68, 0x0e, 0x5f, 0xe0, 0xc8,
];

#[test]
fn a_uuid_is_its_sixteen_bytes_in_order() {
    assert_eq!(ORDER_ID.into_value(), Value::Uuid(ORDER_ID_BYTES));
    assert_eq!(
        Uuid::from_value(ValueRef::Uuid(ORDER_ID_BYTES)),
        Ok(ORDER_ID)
    );
}

#[test]
fn a_uuid_reads_only_uuid_columns() {
    assert_eq!(
        Uuid::from_value(ValueRef::Text("67e55044-10b1-426f-9247-bb680e5fe0c8")),
        Err(FromValueError::WrongType {
            expected: "uuid",
            found: "text"
        })
    );
    assert_eq!(
        Uuid::from_value(ValueRef::Null),
        Err(FromValueError::UnexpectedNull)
    );
    assert_eq!(Option::<Uuid>::from_value(ValueRef::Null), Ok(None));
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: Uuid,
    customer_id: Option<Uuid>,
}

#[test]
fn a_uuid_is_a_query_parameter() {
    let (sql, params) = select(())
        .from(orders)
        .where_(eq(orders.customer_id, Some(ORDER_ID)))
        .to_sql();

    assert_eq!(
        sql,
        r#"select "id", "customer_id" from "orders" where "orders"."customer_id" = $1"#
    );
    assert_eq!(params, [Value::Uuid(ORDER_ID_BYTES)]);
}
