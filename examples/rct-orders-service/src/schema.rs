//! The tables of the service. [`schema`] lists them for the migrations: change a
//! table, then run `examples/migrations.rs` to write the next one.

use mizzle::{Schema, Table};
use rct_orders::domain::{OrderId, orders};

/// An event to publish. Postgres numbers the rows.
#[derive(Debug, Table)]
#[table(schema = "orders", name = "outbox")]
pub struct OutboxRow {
    /// The number of the row.
    #[column(primary_key, generated_always_as_identity)]
    pub id: i64,
    /// What happened, such as `order_cancelled`.
    pub event: String,
    /// The order it happened to.
    pub order_id: OrderId,
}

/// A handled message.
#[derive(Debug, Table)]
#[table(schema = "orders", name = "inbox")]
pub struct InboxRow {
    /// Who handled the message.
    #[column(primary_key)]
    pub consumer: String,
    /// The id that the message came with.
    #[column(primary_key)]
    pub message_id: String,
}

/// Every table of the service, also those of the domain crate.
///
/// ```
/// use rct_orders_service::schema::schema;
///
/// let names: Vec<_> = schema().tables().iter().map(|table| table.info.name).collect();
/// assert_eq!(names, ["orders", "inbox", "outbox"]);
/// ```
#[must_use]
pub fn schema() -> Schema {
    Schema::new().table(orders).table(inbox).table(outbox)
}
