//! `generate`: writes the next migration of a folder, as drizzle-kit does
//! (`drizzle-kit/src/cli/commands/generate-postgres.ts:43`).

use std::path::{Path, PathBuf};

use mizzle::Schema;

use crate::data_loss::{Confirmation, DataLoss, data_losses, with_comment};
use crate::data_loss_questions::data_loss_questions;
use crate::entity::Entity;
use crate::merge::{combined_state, ends_of, unused};
use crate::migrations_folder::MigrationsFolder;
use crate::renamed_entities::RenamedEntities;
use crate::taken_names::taken_names;
use crate::{CommandError, Rename, Snapshot};

/// Stands between two statements in `migration.sql`, on its own line or after `;`.
/// For Postgres it is a comment.
const BREAKPOINT: &str = "--> statement-breakpoint\n";

/// It ends with a line break, because SQL appended to the comment would not run.
const CUSTOM_SQL: &str = "-- Custom SQL migration file, put your code below! --\n";

const MERGE_SQL: &str =
    "-- Joins the migrations of several git branches. There is no SQL to run. --\n";

/// Writes a migration from the last snapshot to `schema`, and returns the path of its
/// SQL. When nothing changed, it only brings `mod.rs` up to date.
///
/// It writes two when enums have new labels and something else changed, because Postgres
/// refuses to use a label in the transaction that adds it. A default, a condition and a
/// text that becomes the enum can use one, so the labels always go first.
pub(crate) fn generate(
    schema: &Schema,
    folder: &Path,
    name: &str,
    renames: &[Rename],
    confirmations: &[Confirmation],
) -> Result<Vec<PathBuf>, CommandError> {
    let mut folder = MigrationsFolder::read(folder)?;
    let mut previous = folder.last_snapshot()?;
    let mut current =
        Snapshot::new(schema, new_id(), [previous.id()])?.after(&previous, renames)?;

    let (renamed, entities) = current.compared_with(&previous);
    let losses = confirmed_losses(&renamed, &entities, confirmations)?;
    let taken_names = taken_names(previous.entities(), &renamed.entities, &entities);
    if !taken_names.is_empty() {
        return Err(CommandError::TakenNames { taken_names });
    }

    let mut sql_paths = Vec::new();
    let labels = current.only_new_labels_since(&previous, new_id());
    let add_labels = labels.statements_since(&previous);
    if !add_labels.is_empty() && !current.statements_since(&labels).is_empty() {
        let name = format!("{name}_labels");
        sql_paths.push(folder.add(&name, labels.clone(), &add_labels.join(BREAKPOINT))?);
        current = current.following(&labels);
        previous = labels;
    }

    let statements: Vec<String> = current
        .statements_since(&previous)
        .into_iter()
        .map(|statement| with_comment(statement, &losses))
        .collect();

    if !statements.is_empty() {
        sql_paths.push(folder.add(name, current, &statements.join(BREAKPOINT))?);
    }
    folder.write_mod_rs()?;
    Ok(sql_paths)
}

/// The changes that can lose data. Fails when the user has not confirmed all of them, or
/// has confirmed something else.
fn confirmed_losses(
    previous: &RenamedEntities,
    current: &[Entity],
    confirmations: &[Confirmation],
) -> Result<Vec<DataLoss>, CommandError> {
    let losses = data_losses(&previous.entities, current);
    let questions = data_loss_questions(previous, current, &losses, confirmations);
    if !questions.is_empty() {
        return Err(CommandError::LosesData { questions });
    }
    let accepts_nothing = |it: &&Confirmation| !losses.iter().any(|loss| it.accepts(loss));
    if let Some(unused) = confirmations.iter().find(accepts_nothing) {
        let argument = unused.to_string();
        return Err(CommandError::UnusedConfirmation { argument });
    }
    Ok(losses)
}

/// Writes a migration for SQL by hand, and returns the path of its SQL. Its snapshot
/// repeats the last one, so a change of the schema stays for the next [`generate`].
pub(crate) fn generate_custom(folder: &Path, name: &str) -> Result<PathBuf, CommandError> {
    let mut folder = MigrationsFolder::read(folder)?;
    let snapshot = folder.last_snapshot()?.repeated(new_id());
    let sql_path = folder.add(name, snapshot, CUSTOM_SQL)?;
    folder.write_mod_rs()?;
    Ok(sql_path)
}

/// Writes a migration without SQL that follows the last one of every git branch, and
/// returns the path of its SQL file. Its snapshot has the changes of all branches.
pub(crate) fn generate_merge(
    schema: &Schema,
    folder: &Path,
    name: &str,
) -> Result<PathBuf, CommandError> {
    let mut folder = MigrationsFolder::read(folder)?;
    let history = folder.snapshots();
    let ends = ends_of(&history);
    if ends.len() < 2 {
        return Err(CommandError::NothingToMerge);
    }
    let combined = combined_state(&history, &ends)
        .map_err(|conflicts| CommandError::BranchesConflict { conflicts })?;

    let combined = Snapshot::of_entities("", combined);

    // The newest is the first, as in Drizzle.
    let end_ids = ends.iter().rev().map(|end| end.id());
    let current = Snapshot::new(schema, new_id(), end_ids)?;
    // The database still has them, and a merge has no SQL. The next `generate` drops them.
    let current = current.with_entities(&unused(combined.entities()));
    let merged = current.after(&combined, &[])?;
    let differences = merged.differences_since(&combined);
    if !differences.is_empty() {
        return Err(CommandError::MoreThanAMerge { differences });
    }

    let sql_path = folder.add(name, merged, MERGE_SQL)?;
    folder.write_mod_rs()?;
    Ok(sql_path)
}

fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}
