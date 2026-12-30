//! drizzle-kit-style migrations for mizzle: schema snapshots, diffs, SQL
//! generation, and `check` for CI. It needs no database. `migrate`, which runs
//! the migrations, belongs to `mizzle-postgres`.
//!
//! A service calls [`run`] in an example, and has the commands `generate` and `check`
//! then (`arguments.rs`, `command.rs`, `generate.rs`, `check.rs`). They use the folder of the
//! migrations (`migrations_folder.rs`). A test of the service can call [`check()`].
//!
//! A [`Schema`](mizzle::Schema) becomes a list of entities
//! (`schema_entities.rs`, `constraint_entities.rs`, `built_in_types.rs`), and a [`Snapshot`] writes them
//! to a file. The difference of two snapshots is a text for each change (`differences.rs`), or a
//! list of SQL statements:
//!
//! - `statements.rs` decides which statements a migration has, and in which order. Its folder has
//!   the renames, the foreign keys and the steps.
//! - `create_sql.rs`, `change_sql.rs`, `alter_column.rs`, `identity.rs`, `sequence.rs` and
//!   `view_options.rs` write the SQL of one entity, with the names and texts of `quoting.rs`.
//! - `converted_columns.rs`, `recreated_columns.rs`, `replaced_enums.rs` and `views.rs` find what
//!   Postgres cannot change in place.
//! - `dependencies.rs` finds which entity uses which other one, and `names_in_sql.rs` looks for a
//!   name in the SQL that a user wrote.
//!
//! A [`Rename`] is applied to the older snapshot first (`rename.rs`, `renamed_entities.rs`,
//! `renamed_label.rs`).
//!
//! `generate` asks before a migration that can lose data (`data_loss.rs`,
//! `data_loss_questions.rs`). A new type of a column is one, unless it keeps every value
//! (`type_change.rs`). `generate` also refuses a constraint or a sequence whose name is taken
//! (`taken_names.rs`). `generate --merge` joins the migrations of several git branches
//! (`merge.rs`). Its folder has the rules for what two branches cannot both do.

mod alter_column;
mod arguments;
mod built_in_types;
mod change_sql;
mod check;
mod command;
mod constraint_entities;
mod converted_columns;
mod create_sql;
mod data_loss;
mod data_loss_questions;
mod default_name;
mod dependencies;
mod differences;
mod entity;
mod generate;
mod identity;
mod merge;
mod migrations_folder;
mod names_in_sql;
mod quoting;
mod recreated_columns;
mod rename;
mod renamed_entities;
mod renamed_label;
mod replaced_enums;
mod schema_entities;
mod schema_error;
mod sequence;
mod snapshot;
mod statements;
mod taken_names;
mod type_change;
mod view_options;
mod views;

pub use check::{CheckError, check};
pub use command::{CommandError, run, run_with_args};
pub use migrations_folder::FolderError;
pub use rename::{Rename, RenameError};
pub use schema_error::{SchemaError, SchemaMistake};
pub use snapshot::Snapshot;
