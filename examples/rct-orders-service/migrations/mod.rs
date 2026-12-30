//! The migrations of this folder. `generate` writes this file, do not edit it.

use mizzle::Migration;

#[rustfmt::skip]
pub const MIGRATIONS: &[Migration] = &[
    Migration::new("20261225010217_create_orders", include_str!("20261225010217_create_orders/migration.sql")),
    Migration::new("20261225203206_number_outbox_with_identity", include_str!("20261225203206_number_outbox_with_identity/migration.sql")),
];
