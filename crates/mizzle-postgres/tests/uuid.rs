//! `uuid` columns on Postgres, read and written as `uuid::Uuid`. Setup and
//! isolation are described in `common/mod.rs`.

mod common;

use common::{assert_postgres_error, connect};
use mizzle::prelude::*;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "orders")]
struct Order {
    #[column(primary_key)]
    id: Uuid,
    customer_id: Option<Uuid>,
}

const CREATE_ORDERS: &str = "create temporary table orders (
    id uuid primary key default gen_random_uuid(),
    customer_id uuid
);";

const ORDER_ID: Uuid = Uuid::from_u128(0x67e5_5044_10b1_426f_9247_bb68_0e5f_e0c8);
const CUSTOMER_ID: Uuid = Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_0001);

fn order() -> Order {
    Order {
        id: ORDER_ID,
        customer_id: Some(CUSTOMER_ID),
    }
}

#[tokio::test]
async fn uuid_values_round_trip() {
    let db = connect(CREATE_ORDERS).await;
    let no_customer = Order {
        id: CUSTOMER_ID,
        customer_id: None,
    };

    db.insert(orders)
        .values(&[order(), no_customer.clone()])
        .await
        .unwrap();
    let rows = db
        .select(())
        .from(orders)
        .order_by(orders.id)
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [no_customer, order()]);
}

#[tokio::test]
async fn postgres_prints_the_same_uuid() {
    let db = connect(CREATE_ORDERS).await;
    db.insert(orders).values(&order()).await.unwrap();

    let text: Vec<(String,)> = db
        .query_raw("select id::text from orders", &[])
        .await
        .unwrap();

    assert_eq!(text, [("67e55044-10b1-426f-9247-bb680e5fe0c8".to_owned(),)]);
}

#[tokio::test]
async fn a_uuid_from_gen_random_uuid_reads_back() {
    let db = connect(CREATE_ORDERS).await;

    let inserted = db
        .insert(orders)
        .values(&PartialRow::new(orders).set(orders.customer_id, Some(CUSTOMER_ID)))
        .returning()
        .await
        .unwrap();

    assert_eq!(inserted[0].id.get_version_num(), 4);
    assert_eq!(inserted[0].customer_id, Some(CUSTOMER_ID));
}

#[tokio::test]
async fn a_uuid_column_compares_with_a_value() {
    let db = connect(CREATE_ORDERS).await;
    let other = Order {
        id: CUSTOMER_ID,
        customer_id: Some(ORDER_ID),
    };
    db.insert(orders)
        .values(&[order(), other.clone()])
        .await
        .unwrap();

    let rows = db
        .select(())
        .from(orders)
        .where_(eq(orders.customer_id, Some(ORDER_ID)))
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [other]);
}

#[tokio::test]
async fn a_uuid_parameter_for_a_text_column_is_a_postgres_error() {
    let db = connect("create temporary table notes (body text not null);").await;

    let error = db
        .query_raw::<(String,)>(
            "select body from notes where body = $1",
            &[(&ORDER_ID.into_value()).into()],
        )
        .await
        .unwrap_err();

    assert_postgres_error(
        error,
        "cannot bind a `uuid` value to a parameter of Postgres type `text`",
    );
}
