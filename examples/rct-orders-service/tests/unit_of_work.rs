//! rct's use cases on Postgres, through the `UnitOfWork` port that
//! `src/postgres.rs` implements with mizzle: the order, its outbox
//! row and the inbox row are saved together or not at all. Setup is in
//! `common/mod.rs`.

#![expect(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

mod common;

use std::sync::Arc;

use common::{at_minute, create_database};
use mizzle::prelude::*;
use mizzle_postgres::Database;
use rct_orders::app::{
    CancelError, Handled, MessageId, OrderEvent, OrderService, StorageError, UnitOfWork,
};
use rct_orders::domain::{Order, OrderError, OrderId, OrderStatus, orders};
use rct_orders_service::postgres::PgUnitOfWork;
use rct_orders_service::schema::{inbox, outbox};

const ORDER: OrderId = OrderId::new(1);

/// A service on a database of its own that holds one placed order, [`ORDER`].
async fn service_with_an_order(test_name: &str) -> (OrderService, Database) {
    let db = create_database(test_name).await;
    let service = OrderService::new(Box::new(PgUnitOfWork::new(db.clone())));
    service.place(ORDER, at_minute(0)).await.unwrap();
    (service, db)
}

/// What is saved, read outside any transaction of the use cases.
#[derive(Debug, PartialEq)]
struct Saved {
    order: Order,
    /// The outbox rows, as event name and order.
    events: Vec<(String, OrderId)>,
    /// The inbox rows, as consumer and message.
    messages: Vec<(String, String)>,
}

async fn saved(db: &Database) -> Saved {
    let order = db.select(()).from(orders).one().await.unwrap();
    let events = db
        .select(())
        .from(outbox)
        .order_by(outbox.id)
        .all()
        .await
        .unwrap();
    let messages = db.select(()).from(inbox).all().await.unwrap();
    Saved {
        order,
        events: events
            .into_iter()
            .map(|row| (row.event, row.order_id))
            .collect(),
        messages: messages
            .into_iter()
            .map(|row| (row.consumer, row.message_id))
            .collect(),
    }
}

fn placed() -> Order {
    Order::new(ORDER, at_minute(0)).with_version(1)
}

fn cancelled() -> Order {
    let (created_at, updated_at) = (at_minute(0), at_minute(5));
    Order::from_raw(ORDER, OrderStatus::Cancelled, created_at, updated_at, 2)
}

fn cancelled_event() -> (String, OrderId) {
    ("order_cancelled".to_owned(), ORDER)
}

fn recorded(message: &str) -> (String, String) {
    ("orders".to_owned(), message.to_owned())
}

#[tokio::test]
async fn cancelling_saves_the_order_and_its_event_together() {
    let (service, db) = service_with_an_order("cancel").await;

    let returned = service.cancel(ORDER, at_minute(5)).await.unwrap();

    assert_eq!(returned, cancelled());
    let expected = Saved {
        order: cancelled(),
        events: vec![cancelled_event()],
        messages: vec![],
    };
    assert_eq!(saved(&db).await, expected);
}

#[tokio::test]
async fn cancelling_an_unknown_order_is_not_found() {
    let (service, _db) = service_with_an_order("unknown_order").await;

    let error = service
        .cancel(OrderId::new(9), at_minute(5))
        .await
        .unwrap_err();

    assert!(
        matches!(error, CancelError::NotFound(id) if id == OrderId::new(9)),
        "{error:?}"
    );
}

/// Two requests load the same version. The second to save must not overwrite
/// the first, and none of its other writes may stay.
#[tokio::test]
async fn saving_a_stale_order_is_a_conflict() {
    let (_service, db) = service_with_an_order("stale_order").await;
    let uow = PgUnitOfWork::new(db.clone());

    let mut first = uow.begin().await.unwrap();
    let mut second = uow.begin().await.unwrap();
    let mut first_copy = first.orders().get(ORDER).await.unwrap().unwrap();
    let mut second_copy = second.orders().get(ORDER).await.unwrap().unwrap();
    first_copy.cancel(at_minute(5)).unwrap();
    second_copy.cancel(at_minute(6)).unwrap();

    let message = MessageId::new("message-1");
    assert!(second.inbox().record(&message).await.unwrap());
    first.orders().save(first_copy).await.unwrap();
    first.commit().await.unwrap();
    let error = second.orders().save(second_copy).await.unwrap_err();
    drop(second);

    assert!(matches!(error, StorageError::Conflict), "{error:?}");
    let expected = Saved {
        order: cancelled(),
        events: vec![],
        messages: vec![],
    };
    assert_eq!(saved(&db).await, expected);
}

#[tokio::test]
async fn placing_an_order_under_a_taken_id_is_a_conflict() {
    let (service, db) = service_with_an_order("taken_id").await;

    let error = service.place(ORDER, at_minute(5)).await.unwrap_err();

    assert!(matches!(error, StorageError::Conflict), "{error:?}");
    assert_eq!(saved(&db).await.order, placed());
}

#[tokio::test]
async fn a_redelivered_message_has_no_second_effect() {
    let (service, db) = service_with_an_order("redelivery").await;
    let message = MessageId::new("message-1");

    let first = service
        .on_cancel_requested(&message, ORDER, at_minute(5))
        .await
        .unwrap();
    let second = service
        .on_cancel_requested(&message, ORDER, at_minute(6))
        .await
        .unwrap();

    assert_eq!((first, second), (Handled::Done, Handled::Duplicate));
    let expected = Saved {
        order: cancelled(),
        events: vec![cancelled_event()],
        messages: vec![recorded("message-1")],
    };
    assert_eq!(saved(&db).await, expected);
}

/// Two consumers in tasks of their own, as a service runs them. The second
/// insert into the inbox waits until the first transaction ends.
#[tokio::test]
async fn a_message_delivered_twice_at_once_is_handled_once() {
    let (service, db) = service_with_an_order("delivered_twice").await;
    let service = Arc::new(service);

    let deliver = || {
        let service = Arc::clone(&service);
        tokio::spawn(async move {
            let message = MessageId::new("message-1");
            service
                .on_cancel_requested(&message, ORDER, at_minute(5))
                .await
        })
    };
    let (one, other) = (deliver(), deliver());
    let results = [one.await.unwrap().unwrap(), other.await.unwrap().unwrap()];

    assert!(results.contains(&Handled::Done), "{results:?}");
    assert!(results.contains(&Handled::Duplicate), "{results:?}");
    let expected = Saved {
        order: cancelled(),
        events: vec![cancelled_event()],
        messages: vec![recorded("message-1")],
    };
    assert_eq!(saved(&db).await, expected);
}

/// The use case returns early through `?`, which drops its transaction. The
/// message must not count as handled.
#[tokio::test]
async fn a_failed_use_case_does_not_record_its_message() {
    let (service, db) = service_with_an_order("failed_use_case").await;
    service.cancel(ORDER, at_minute(5)).await.unwrap();

    let error = service
        .on_cancel_requested(&MessageId::new("message-1"), ORDER, at_minute(6))
        .await
        .unwrap_err();

    assert!(
        matches!(error, CancelError::Domain(OrderError::AlreadyCancelled)),
        "{error:?}"
    );
    let expected = Saved {
        order: cancelled(),
        events: vec![cancelled_event()],
        messages: vec![],
    };
    assert_eq!(saved(&db).await, expected);
}

/// A crash after the last write and before the commit: nothing is saved, and
/// the redelivered message is handled as if it were new.
#[tokio::test]
async fn dropping_the_transaction_undoes_every_write() {
    let (service, db) = service_with_an_order("dropped").await;
    let message = MessageId::new("message-1");

    let mut tx = PgUnitOfWork::new(db.clone()).begin().await.unwrap();
    assert!(tx.inbox().record(&message).await.unwrap());
    let mut order = tx.orders().get(ORDER).await.unwrap().unwrap();
    order.cancel(at_minute(5)).unwrap();
    tx.orders().save(order).await.unwrap();
    let event = OrderEvent::Cancelled(ORDER);
    tx.outbox().add(event).await.unwrap();
    drop(tx);

    let nothing_happened = Saved {
        order: placed(),
        events: vec![],
        messages: vec![],
    };
    assert_eq!(saved(&db).await, nothing_happened);
    let redelivered = service
        .on_cancel_requested(&message, ORDER, at_minute(5))
        .await
        .unwrap();
    assert_eq!(redelivered, Handled::Done);
    assert_eq!(saved(&db).await.order, cancelled());
}
