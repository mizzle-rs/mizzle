//! The tables of a service that keeps notes, as its migrations create them.
//!
//! - `examples/migrations.rs` writes a new migration after a table changed.
//! - `migrations/` is written by that example.
//! - `src/main.rs` runs the migrations when the service starts.
//! - `tests/migrations.rs` fails when a table changed without a migration.

use mizzle::{Schema, Table};

/// A note.
#[derive(Debug, Table)]
#[table(schema = "notes_service", name = "notes")]
pub struct Note {
    /// Postgres numbers the notes.
    #[column(primary_key, generated_always_as_identity)]
    pub id: i64,
    /// What the note says.
    pub text: String,
    /// Whether the note stays at the top of the list.
    #[column(default = false)]
    pub pinned: bool,
}

/// Every table of the service. A new table has to be added here.
#[must_use]
pub fn schema() -> Schema {
    Schema::new().table(notes)
}
