//! The commands for the migrations of this service. They need no database.
//!
//! ```sh
//! cargo run -p rct-orders-service --example migrations -- generate --name add_order_note
//! cargo run -p rct-orders-service --example migrations -- check
//! ```

use std::process::ExitCode;

use rct_orders_service::schema::schema;

fn main() -> ExitCode {
    mizzle_kit::run(
        &schema(),
        concat!(env!("CARGO_MANIFEST_DIR"), "/migrations"),
    )
}
