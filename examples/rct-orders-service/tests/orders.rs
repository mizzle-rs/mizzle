//! The table of the domain crate on Postgres, with the driver that only the
//! service depends on. Setup is in `common/mod.rs`.

mod common;

use common::{at_minute, create_database};
use mizzle::prelude::*;
use rct_orders::domain::{Order, OrderError, OrderId, OrderStatus, orders};

fn placed_order(id: i64, minute: i64) -> Order {
    Order::new(OrderId::new(id), at_minute(minute))
}

#[tokio::test]
async fn placed_orders_load_into_the_domain_struct() {
    let db = create_database("placed_orders_load").await;
    let mut cancelled = placed_order(2, 1);
    cancelled.cancel(at_minute(5)).unwrap();
    let stored = [placed_order(1, 0), cancelled, placed_order(3, 2)];
    db.insert(orders).values(&stored).await.unwrap();

    let placed = db
        .select(())
        .from(orders)
        .where_(eq(orders.status, OrderStatus::Placed))
        .order_by(desc(orders.created_at))
        .all()
        .await
        .unwrap();

    assert_eq!(placed, [placed_order(3, 2), placed_order(1, 0)]);
}

#[tokio::test]
async fn a_loaded_order_keeps_its_business_rules() {
    let db = create_database("business_rules").await;
    let mut order = placed_order(1, 0);
    order.cancel(at_minute(5)).unwrap();
    db.insert(orders).values(&order).await.unwrap();

    let mut loaded = db
        .select(())
        .from(orders)
        .where_(eq(orders.id, OrderId::new(1)))
        .one()
        .await
        .unwrap();

    assert_eq!(loaded.status(), OrderStatus::Cancelled);
    assert_eq!(loaded.created_at(), at_minute(0));
    assert_eq!(loaded.updated_at(), at_minute(5));
    assert_eq!(
        loaded.cancel(at_minute(6)),
        Err(OrderError::AlreadyCancelled)
    );
}

#[tokio::test]
async fn a_new_order_is_saved_from_a_borrowed_domain_struct() {
    let db = create_database("borrowed_struct").await;
    let order = placed_order(4, 0);

    let saved = db.insert(orders).values(&order).returning().one().await;

    assert_eq!(saved.unwrap(), order);
}
