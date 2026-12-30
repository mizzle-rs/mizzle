//! [`check()`]: whether the migrations of a service are up to date, for CI.

use std::path::{Path, PathBuf};

use mizzle::Schema;

use crate::migrations_folder::MigrationsFolder;
use crate::{FolderError, SchemaError, Snapshot};

/// Checks that the migrations in `folder` create `schema`, and that `mod.rs` lists all
/// of them. It passes when `generate` would write nothing. It needs no database and
/// changes no file.
///
/// Call it in a test of the service, so CI fails when somebody changes a table and
/// forgets the migration:
///
/// ```no_run
/// # use mizzle::Schema;
/// # fn schema() -> Schema { Schema::new() }
/// #[test]
/// fn migrations_match_the_schema() {
///     mizzle_kit::check(&schema(), concat!(env!("CARGO_MANIFEST_DIR"), "/migrations")).unwrap();
/// }
/// ```
///
/// It compares the schema with the newest `snapshot.json`, so it does not notice when
/// somebody edits a `migration.sql` or changes the database by hand.
///
/// # Errors
///
/// Fails when the schema differs from the newest migration, when two migrations follow
/// the same one and no `generate --merge` joined them, when `mod.rs` is missing or out of
/// date, and when the folder or the schema has a mistake that also stops `generate`.
pub fn check(schema: &Schema, folder: impl AsRef<Path>) -> Result<(), CheckError> {
    let folder = MigrationsFolder::read(folder.as_ref())?;
    let newest = folder.last_snapshot()?;
    // The id is not compared, and nothing is written.
    let current = Snapshot::new(schema, "", [newest.id()])?;

    let differences = current.differences_since(&newest);
    if !differences.is_empty() {
        return Err(CheckError::SchemaChanged { differences });
    }
    if !folder.mod_rs_is_up_to_date()? {
        return Err(CheckError::OutdatedModRs {
            path: folder.mod_rs_path(),
        });
    }
    Ok(())
}

/// Why [`check()`] failed.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CheckError {
    /// The migrations folder cannot be used, for example because two migrations follow
    /// the same one.
    #[error(transparent)]
    Folder(#[from] FolderError),
    /// No migration can create the schema.
    #[error(transparent)]
    Schema(#[from] SchemaError),
    /// The schema has a change that no migration has.
    #[error(
        "the schema differs from the migrations, run `generate` to write the next one:\n- {}",
        differences.join("\n- ")
    )]
    SchemaChanged {
        /// The changes, such as ``column `public.users.email` is new``.
        differences: Vec<String>,
    },
    /// `mod.rs` is missing, or is not what `generate` writes for the folder. The binary
    /// would not have the right migrations.
    #[error(
        "`{}` is not the list of the migrations in the folder: run `generate`, \
         which writes the file again",
        path.display()
    )]
    OutdatedModRs {
        /// The file.
        path: PathBuf,
    },
}
