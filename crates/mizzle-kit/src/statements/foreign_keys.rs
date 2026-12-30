//! The foreign keys that a migration drops or creates again, also because of what they use. A
//! new one is in `create_new` of `statements.rs`.

use super::Migration;
use super::renames::schema_before_the_move;
use super::step::Step;
use crate::change_sql::{drop_constraint, replace_foreign_key};
use crate::create_sql::add_foreign_key;
use crate::dependencies::needs;
use crate::differences::find_same;
use crate::entity::{Entity, ForeignKeyEntity};

/// The foreign keys of `previous` that are removed or replaced. Postgres does not drop
/// what a foreign key uses, and refuses two columns whose types cannot be compared. So a
/// foreign key goes first when what it uses is dropped or gets another type, and comes
/// back at the end. This also holds for one that did not change itself, where Drizzle's
/// migration fails.
pub(super) fn change_foreign_keys(migration: &Migration<'_>) -> Vec<(Step, String)> {
    let is_table_removed = |schema: &str, table: &str| {
        migration.removed.iter().any(
            |entity| matches!(entity, Entity::Table(it) if it.schema == schema && it.name == table),
        )
    };

    let mut statements = Vec::new();
    for old in migration.previous {
        let Entity::ForeignKey(old_key) = old else {
            continue;
        };
        let drops_its_target = is_table_removed(&old_key.schema_to, &old_key.table_to);
        let drop = || drop_foreign_key(old_key, drops_its_target, migration.renames);

        if is_table_removed(&old_key.schema, &old_key.table) {
            // It goes with its table, unless the table that it references is dropped first.
            let references_its_own_table =
                old_key.schema_to == old_key.schema && old_key.table_to == old_key.table;
            if !references_its_own_table && drops_its_target {
                statements.push(drop());
            }
            continue;
        }

        let Some(Entity::ForeignKey(new_key)) = find_same(migration.current, old) else {
            statements.push(drop());
            continue;
        };
        let is_changed = (migration.changed.iter()).any(|(entity, _)| *entity == old);
        if is_in_the_way(old_key, migration) {
            statements.push(drop());
            statements.push((Step::AddForeignKey, add_foreign_key(new_key)));
        } else if is_changed && migration.drops_a_column_of(old) {
            statements.push((Step::AddForeignKey, add_foreign_key(new_key)));
        } else if is_changed {
            statements.push((Step::ReplaceForeignKey, replace_foreign_key(new_key)));
        }
    }
    statements
}

/// Whether Postgres would refuse another statement of the migration while `key` exists.
fn is_in_the_way(key: &ForeignKeyEntity, migration: &Migration<'_>) -> bool {
    // A changed column that the key references is only in the way when its values are
    // converted.
    let replaces_what_it_needs =
        |old: &Entity| !matches!(old, Entity::Column(_)) && needs(key, old);
    migration.converted_columns.are_used_by(key)
        || migration.recreated_columns.are_used_by(key)
        || migration.removed.iter().any(|entity| needs(key, entity))
        || (migration.changed.iter()).any(|(old, _)| replaces_what_it_needs(old))
}

/// Drops a foreign key, as Drizzle does after its table moved to another schema. When the
/// table that it references is dropped, that is too late and Drizzle's migration fails.
fn drop_foreign_key(
    key: &ForeignKeyEntity,
    drops_its_target: bool,
    renames: &[(Entity, Entity)],
) -> (Step, String) {
    match schema_before_the_move(&key.schema, &key.table, renames) {
        Some(_) if !drops_its_target => (
            Step::DropForeignKeyOfMovedTable,
            drop_constraint(&key.schema, &key.table, &key.name),
        ),
        old_schema => (
            Step::DropForeignKey,
            drop_constraint(old_schema.unwrap_or(&key.schema), &key.table, &key.name),
        ),
    }
}
