//! [`RecreatedColumns`]: the generated columns that a migration drops and adds again,
//! because Postgres 17 is the first version that can change an expression, and drizzle-kit
//! writes SQL for older ones (`drizzle-kit/src/dialects/postgres/diff.ts:986`).

use crate::converted_columns::{ConvertedColumns, with_old_names};
use crate::dependencies::{is_dropped_with, uses_column};
use crate::differences::find_same;
use crate::entity::{ColumnEntity, Entity, ForeignKeyEntity};

/// The columns that are dropped and added again, as they are before the migration.
pub(crate) struct RecreatedColumns<'a> {
    columns: Vec<&'a ColumnEntity>,
    /// Also with the names from before the renames, which an expression can still have.
    with_old_names: Vec<&'a ColumnEntity>,
}

impl<'a> RecreatedColumns<'a> {
    pub(crate) fn new(
        previous: &'a [Entity],
        current: &[Entity],
        renames: &'a [(Entity, Entity)],
        converted_columns: &ConvertedColumns<'_>,
    ) -> Self {
        let mut columns = Vec::new();
        for entity in previous {
            if let Entity::Column(old) = entity
                && let Some(Entity::Column(new)) = find_same(current, entity)
                && new.generated.is_some()
                && (old.generated != new.generated
                    // Postgres would keep the old values, `0.3300` as `numeric(10,4)`.
                    || converted_columns.contains(old)
                    // Postgres refuses to convert a column that a generated one uses.
                    || converted_columns.are_named_in(entity))
            {
                columns.push(old);
            }
        }
        let with_old_names = with_old_names(columns.clone(), renames);
        Self {
            columns,
            with_old_names,
        }
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &'a ColumnEntity> {
        self.columns.iter().copied()
    }

    /// Whether the foreign key has or references such a column.
    pub(crate) fn are_used_by(&self, key: &ForeignKeyEntity) -> bool {
        self.columns.iter().any(|column| uses_column(key, column))
    }

    /// `previous` without the columns, and without the indexes and constraints that Postgres
    /// drops together with them. So all of them are new for the migration. The foreign keys
    /// stay, because Drizzle drops them with a statement of their own.
    pub(crate) fn remove_from(&self, previous: &[Entity]) -> Vec<Entity> {
        let is_dropped = |entity: &Entity| match entity {
            Entity::Column(column) => self.columns.contains(&column),
            Entity::ForeignKey(_) => false,
            _ => (self.with_old_names.iter()).any(|column| is_dropped_with(entity, column)),
        };
        previous
            .iter()
            .filter(|entity| !is_dropped(entity))
            .cloned()
            .collect()
    }
}
