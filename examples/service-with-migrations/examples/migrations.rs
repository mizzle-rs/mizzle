//! The commands for the migrations of this service. They need no database.
//!
//! ```sh
//! cargo run -p service-with-migrations --example migrations -- generate --name add_author
//! cargo run -p service-with-migrations --example migrations -- check
//! ```

use std::process::ExitCode;

use service_with_migrations::schema;

fn main() -> ExitCode {
    mizzle_kit::run(
        &schema(),
        concat!(env!("CARGO_MANIFEST_DIR"), "/migrations"),
    )
}
