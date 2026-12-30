//! The ports of `rct_orders::app` on Postgres.
//!
//! `PgTransaction` owns one `mizzle_postgres::Transaction` and is the
//! repository, the outbox and the inbox at once, so all three write in it.

use async_trait::async_trait;
use mizzle::prelude::*;
use mizzle_postgres::Database;
use rct_orders::app::{
    Inbox, MessageId, OrderEvent, OrderRepo, Outbox, StorageError, Transaction, UnitOfWork,
};
use rct_orders::domain::{Order, OrderId, orders};

use crate::schema::{InboxRow, inbox, outbox};

/// Names this service in the inbox, which other consumers may share.
const CONSUMER: &str = "orders";

/// Opens transactions on a connection pool.
#[derive(Debug)]
pub struct PgUnitOfWork {
    db: Database,
}

impl PgUnitOfWork {
    /// Opens them on `db`.
    #[must_use]
    pub fn new(db: Database) -> Self {
        Self { db }
    }
}

#[async_trait]
impl UnitOfWork for PgUnitOfWork {
    async fn begin(&self) -> Result<Box<dyn Transaction>, StorageError> {
        let tx = self.db.begin().await.map_err(unavailable)?;
        Ok(Box::new(PgTransaction { tx }))
    }
}

struct PgTransaction {
    tx: mizzle_postgres::Transaction,
}

#[async_trait]
impl Transaction for PgTransaction {
    fn orders(&mut self) -> &mut dyn OrderRepo {
        self
    }

    fn outbox(&mut self) -> &mut dyn Outbox {
        self
    }

    fn inbox(&mut self) -> &mut dyn Inbox {
        self
    }

    async fn commit(self: Box<Self>) -> Result<(), StorageError> {
        self.tx.commit().await.map_err(unavailable)
    }
}

#[async_trait]
impl OrderRepo for PgTransaction {
    async fn get(&mut self, id: OrderId) -> Result<Option<Order>, StorageError> {
        self.tx
            .select(())
            .from(orders)
            .where_(eq(orders.id, id))
            .optional()
            .await
            .map_err(unavailable)
    }

    async fn save(&mut self, order: Order) -> Result<Order, StorageError> {
        let loaded_version = order.version();
        let order = order.with_version(loaded_version + 1);
        let saved_rows = if loaded_version == 0 {
            self.tx
                .insert(orders)
                .values(&order)
                .on_conflict_do_nothing(DoNothing::target(orders.id))
                .await
        } else {
            self.tx
                .update(orders)
                .set(orders.status, order.status())
                .set(orders.updated_at, order.updated_at())
                .set(orders.version, order.version())
                .where_(and([
                    eq(orders.id, order.id()),
                    eq(orders.version, loaded_version),
                ]))
                .await
        }
        .map_err(unavailable)?;
        if saved_rows == 0 {
            return Err(StorageError::Conflict);
        }
        Ok(order)
    }
}

#[async_trait]
impl Outbox for PgTransaction {
    async fn add(&mut self, event: OrderEvent) -> Result<(), StorageError> {
        let (name, order_id) = match event {
            OrderEvent::Cancelled(id) => ("order_cancelled", id),
        };
        let row = PartialRow::new(outbox)
            .set(outbox.event, name)
            .set(outbox.order_id, order_id);
        self.tx
            .insert(outbox)
            .values(&row)
            .await
            .map_err(unavailable)?;
        Ok(())
    }
}

#[async_trait]
impl Inbox for PgTransaction {
    async fn record(&mut self, message: &MessageId) -> Result<bool, StorageError> {
        let row = InboxRow {
            consumer: CONSUMER.to_owned(),
            message_id: message.as_str().to_owned(),
        };
        let inserted_rows = self
            .tx
            .insert(inbox)
            .values(&row)
            .on_conflict_do_nothing(DoNothing::target((inbox.consumer, inbox.message_id)))
            .await
            .map_err(unavailable)?;
        Ok(inserted_rows == 1)
    }
}

fn unavailable(error: mizzle_postgres::Error) -> StorageError {
    StorageError::Unavailable(Box::new(error))
}
