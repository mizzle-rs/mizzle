//! [`ConvertedColumns`]: the columns whose values a migration converts, and what Postgres
//! cannot keep on them, or on an enum that is created again, meanwhile.

use crate::alter_column::gets_new_type;
use crate::dependencies::{casts_to_enum, uses_column, uses_in_expression};
use crate::entity::{ColumnEntity, Entity, EnumEntity, ForeignKeyEntity};
use crate::replaced_enums::ReplacedEnums;

/// The columns that get another type or whose enum is created again, before the migration.
/// A renamed one is there with its new name and with its old one, which an expression of
/// the last migration still has.
pub(crate) struct ConvertedColumns<'a> {
    columns: Vec<&'a ColumnEntity>,
    /// The enums that are created again, also with their old names.
    replaced_enums: Vec<EnumEntity>,
}

impl<'a> ConvertedColumns<'a> {
    /// `changed` and `renames` are pairs of old and new.
    pub(crate) fn new(
        changed: &[(&'a Entity, &'a Entity)],
        renames: &'a [(Entity, Entity)],
        replaced_enums: &ReplacedEnums<'a>,
    ) -> Self {
        let mut columns: Vec<&ColumnEntity> = replaced_enums.columns().collect();
        for (old, new) in changed {
            if let (Entity::Column(old), Entity::Column(new)) = (old, new)
                && gets_new_type(old, new)
            {
                columns.push(old);
            }
        }

        Self {
            columns: with_old_names(columns, renames),
            replaced_enums: replaced_enums.with_old_names().cloned().collect(),
        }
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &'a ColumnEntity> {
        self.columns.iter().copied()
    }

    pub(crate) fn contains(&self, column: &ColumnEntity) -> bool {
        self.columns.contains(&column)
    }

    /// Whether `entity` is a check, a generated column or an index with an expression that
    /// names such a column, or that casts to an enum which is created again.
    /// Postgres refuses most of them (`operator does not exist: integer <> text`), and in
    /// the others it keeps the constants of the old type. Creating all of them again is
    /// not slower, because Postgres reads the whole table for them in any case.
    pub(crate) fn are_named_in(&self, entity: &Entity) -> bool {
        (self.columns.iter()).any(|column| uses_in_expression(entity, column))
            || (self.replaced_enums.iter()).any(|it| casts_to_enum(entity, it))
    }

    /// Whether the foreign key has or references such a column. Postgres refuses two columns
    /// whose types cannot be compared.
    pub(crate) fn are_used_by(&self, key: &ForeignKeyEntity) -> bool {
        self.columns.iter().any(|column| uses_column(key, column))
    }
}

/// `columns`, and each renamed one of them once more with the name that it had before.
pub(crate) fn with_old_names<'a>(
    mut columns: Vec<&'a ColumnEntity>,
    renames: &'a [(Entity, Entity)],
) -> Vec<&'a ColumnEntity> {
    let is_listed = |renamed: &ColumnEntity| {
        columns.iter().any(|column| {
            column.schema == renamed.schema
                && column.table == renamed.table
                && column.name == renamed.name
        })
    };
    let mut old_names = Vec::new();
    for rename in renames {
        if let (Entity::Column(old), Entity::Column(new)) = rename
            && is_listed(new)
        {
            old_names.push(old);
        }
    }
    columns.extend(old_names);
    columns
}
