//! Use cases, and the ports they need: traits that the service implements.
//!
//! The ports are the ones in rct's `docs/architecture-exploration.md`
//! ("Transactions" in section 6). [`UnitOfWork`] opens a [`Transaction`], and
//! the repository, the outbox and the inbox all write through it, so their
//! rows are saved together. No type of the database library shows up here.
//! `examples/rct-orders-service/src/postgres.rs` implements the ports with
//! mizzle.
//!
//! rct injects a clock and an id generator. Here the caller passes both
//! values.

use async_trait::async_trait;
use jiff::Timestamp;

use crate::domain::{Order, OrderError, OrderId};

// ---- Ports ----

/// Opens transactions.
#[async_trait]
pub trait UnitOfWork: Send + Sync {
    /// Begins a transaction.
    async fn begin(&self) -> Result<Box<dyn Transaction>, StorageError>;
}

/// An open transaction. Dropping it without [`commit`](Self::commit) rolls
/// everything back.
#[async_trait]
pub trait Transaction: Send {
    /// The orders, read and written in this transaction.
    fn orders(&mut self) -> &mut dyn OrderRepo;
    /// The events to publish once this transaction commits.
    fn outbox(&mut self) -> &mut dyn Outbox;
    /// The messages handled so far.
    fn inbox(&mut self) -> &mut dyn Inbox;
    /// Saves every write of the transaction.
    async fn commit(self: Box<Self>) -> Result<(), StorageError>;
}

/// Loads and stores orders.
#[async_trait]
pub trait OrderRepo: Send {
    /// The order, or `None` if there is none with this id.
    async fn get(&mut self, id: OrderId) -> Result<Option<Order>, StorageError>;
    /// Stores the order and returns it with its new version. Fails with
    /// [`StorageError::Conflict`] when the stored version is not
    /// `order.version()`, so concurrent changes cannot overwrite each other.
    async fn save(&mut self, order: Order) -> Result<Order, StorageError>;
}

/// Events to publish. A relay reads them after the commit and sends them.
#[async_trait]
pub trait Outbox: Send {
    /// Adds an event.
    async fn add(&mut self, event: OrderEvent) -> Result<(), StorageError>;
}

/// Messages handled before, so that a redelivered one has no second effect.
#[async_trait]
pub trait Inbox: Send {
    /// Records the message. `false` means that it was recorded before.
    async fn record(&mut self, message: &MessageId) -> Result<bool, StorageError>;
}

/// Something that happened to an order, for other services to know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderEvent {
    /// The order was cancelled.
    Cancelled(OrderId),
}

/// The identity of a consumed message.
///
/// ```
/// use rct_orders::app::MessageId;
///
/// assert_eq!(MessageId::new("message-1").as_str(), "message-1");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageId(String);

impl MessageId {
    /// Wraps the id that the broker or the sender gave the message.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// The id as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Why the storage did not do what a use case asked.
#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    /// Another transaction changed the order since it was loaded.
    #[error("changed by another transaction")]
    Conflict,
    /// The storage failed. Adapters put the driver's error inside.
    #[error("storage unavailable")]
    Unavailable(#[source] Box<dyn std::error::Error + Send + Sync>),
}

// ---- Use cases ----

/// Why an order was not cancelled.
#[derive(Debug, thiserror::Error)]
pub enum CancelError {
    /// There is no such order.
    #[error("order {0} not found")]
    NotFound(OrderId),
    /// A business rule forbids it.
    #[error(transparent)]
    Domain(#[from] OrderError),
    /// The storage failed, or another transaction was faster.
    #[error(transparent)]
    Storage(#[from] StorageError),
}

/// What became of a consumed message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handled {
    /// The message took effect.
    Done,
    /// The message was handled before, so nothing changed.
    Duplicate,
}

/// The use cases of orders. Each public method is one entry point and owns
/// its transaction: an error returns early, which drops the transaction and
/// undoes its writes.
///
/// ```
/// use jiff::Timestamp;
/// use rct_orders::app::{CancelError, OrderService, StorageError};
/// use rct_orders::domain::OrderId;
///
/// /// An HTTP handler's status code for `DELETE /orders/{id}`.
/// async fn cancel_order(service: &OrderService, id: OrderId) -> u16 {
///     match service.cancel(id, Timestamp::now()).await {
///         Ok(_order) => 200,
///         Err(CancelError::NotFound(_)) => 404,
///         Err(CancelError::Domain(_) | CancelError::Storage(StorageError::Conflict)) => 409,
///         Err(CancelError::Storage(StorageError::Unavailable(_))) => 503,
///     }
/// }
/// ```
pub struct OrderService {
    uow: Box<dyn UnitOfWork>,
}

impl OrderService {
    /// The use cases on the given storage.
    #[must_use]
    pub fn new(uow: Box<dyn UnitOfWork>) -> Self {
        Self { uow }
    }

    /// Places an order and returns it as stored.
    pub async fn place(&self, id: OrderId, now: Timestamp) -> Result<Order, StorageError> {
        let mut tx = self.uow.begin().await?;
        let order = tx.orders().save(Order::new(id, now)).await?;
        tx.commit().await?;
        Ok(order)
    }

    /// Cancels an order on a direct request, such as an HTTP call.
    pub async fn cancel(&self, id: OrderId, now: Timestamp) -> Result<Order, CancelError> {
        let mut tx = self.uow.begin().await?;
        let order = cancel_in(tx.as_mut(), id, now).await?;
        tx.commit().await?;
        Ok(order)
    }

    /// Cancels an order because a message asked for it. Safe to call again
    /// with the same message.
    pub async fn on_cancel_requested(
        &self,
        message: &MessageId,
        id: OrderId,
        now: Timestamp,
    ) -> Result<Handled, CancelError> {
        let mut tx = self.uow.begin().await?;
        if !tx.inbox().record(message).await? {
            return Ok(Handled::Duplicate);
        }
        cancel_in(tx.as_mut(), id, now).await?;
        tx.commit().await?;
        Ok(Handled::Done)
    }
}

/// The work both ways to cancel share. It never commits: its caller does.
async fn cancel_in(
    tx: &mut dyn Transaction,
    id: OrderId,
    now: Timestamp,
) -> Result<Order, CancelError> {
    let mut order = tx
        .orders()
        .get(id)
        .await?
        .ok_or(CancelError::NotFound(id))?;
    order.cancel(now)?;
    let order = tx.orders().save(order).await?;
    tx.outbox().add(OrderEvent::Cancelled(id)).await?;
    Ok(order)
}
