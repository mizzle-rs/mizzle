//! The migrations of this folder. `generate` writes this file, do not edit it.

use mizzle::Migration;

#[rustfmt::skip]
pub const MIGRATIONS: &[Migration] = &[
    Migration::new("20261230151951_create_notes", include_str!("20261230151951_create_notes/migration.sql")),
    Migration::new("20261230151953_add_pinned", include_str!("20261230151953_add_pinned/migration.sql")),
];
