//! Entities, value objects and business rules, as in rct's
//! `orders-core/src/domain.rs`.
//!
//! One departure from rct: the id and the version are `i64` where rct has
//! `u64`, because Postgres has no unsigned `bigint`.

use std::fmt;

use jiff::Timestamp;
use mizzle::{FromValue, IntoValue, Table};

/// The identity of an order, stored as `bigint`.
///
/// ```
/// use rct_orders::domain::OrderId;
///
/// assert_eq!(OrderId::new(7).get(), 7);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, IntoValue, FromValue)]
pub struct OrderId(i64);

impl OrderId {
    /// Wraps a raw id.
    #[must_use]
    pub const fn new(value: i64) -> Self {
        Self(value)
    }

    /// The raw id.
    #[must_use]
    pub fn get(self) -> i64 {
        self.0
    }
}

impl fmt::Display for OrderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Where an order is in its life, stored as `text` under its name in lower case.
///
/// ```
/// use mizzle::{IntoValue, Value};
/// use rct_orders::domain::OrderStatus;
///
/// assert_eq!(OrderStatus::Cancelled.into_value(), Value::Text("cancelled".to_owned()));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, IntoValue, FromValue)]
pub enum OrderStatus {
    /// The customer placed the order.
    Placed,
    /// The order was cancelled.
    Cancelled,
}

/// A business rule was broken.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OrderError {
    /// The order is already cancelled.
    #[error("order is already cancelled")]
    AlreadyCancelled,
}

/// An order, with private fields and getters named like them. The derive
/// adds the table value [`orders`] beside it and leaves the struct alone.
///
/// ```
/// use jiff::Timestamp;
/// use rct_orders::domain::{Order, OrderError, OrderId, OrderStatus};
///
/// let now = Timestamp::UNIX_EPOCH;
/// let mut order = Order::new(OrderId::new(1), now);
/// assert_eq!(order.status(), OrderStatus::Placed);
/// assert_eq!(order.cancel(now), Ok(()));
/// assert_eq!(order.cancel(now), Err(OrderError::AlreadyCancelled));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Table)]
#[table(schema = "orders", name = "orders")]
pub struct Order {
    #[column(primary_key)]
    id: OrderId,
    status: OrderStatus,
    created_at: Timestamp,
    updated_at: Timestamp,
    /// Version last read from storage, 0 when not stored yet.
    version: i64,
}

impl Order {
    /// A newly placed order, not stored yet.
    #[must_use]
    pub fn new(id: OrderId, now: Timestamp) -> Self {
        Self::from_raw(id, OrderStatus::Placed, now, now, 0)
    }

    /// An order in any state, for loading from storage.
    #[must_use]
    pub fn from_raw(
        id: OrderId,
        status: OrderStatus,
        created_at: Timestamp,
        updated_at: Timestamp,
        version: i64,
    ) -> Self {
        Self {
            id,
            status,
            created_at,
            updated_at,
            version,
        }
    }

    /// The order's identity.
    #[must_use]
    pub fn id(&self) -> OrderId {
        self.id
    }

    /// Where the order is in its life.
    #[must_use]
    pub fn status(&self) -> OrderStatus {
        self.status
    }

    /// When the order was placed.
    #[must_use]
    pub fn created_at(&self) -> Timestamp {
        self.created_at
    }

    /// When the order last changed.
    #[must_use]
    pub fn updated_at(&self) -> Timestamp {
        self.updated_at
    }

    /// The version last read from storage, 0 when not stored yet.
    #[must_use]
    pub fn version(&self) -> i64 {
        self.version
    }

    /// The same order at another version. Repositories call it when they
    /// write.
    #[must_use]
    pub fn with_version(mut self, version: i64) -> Self {
        self.version = version;
        self
    }

    /// Cancels the order.
    ///
    /// # Errors
    ///
    /// [`OrderError::AlreadyCancelled`] if it is cancelled already.
    pub fn cancel(&mut self, now: Timestamp) -> Result<(), OrderError> {
        if self.status == OrderStatus::Cancelled {
            return Err(OrderError::AlreadyCancelled);
        }
        self.status = OrderStatus::Cancelled;
        self.updated_at = now;
        Ok(())
    }
}
