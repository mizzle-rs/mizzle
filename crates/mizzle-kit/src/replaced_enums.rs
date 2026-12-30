//! Enums whose labels changed. Postgres can only add a label ([`add_labels`]). When one is
//! gone or has another place, the enum is dropped and created again, and its columns are
//! texts in between ([`ReplacedEnums`]). Drizzle does the same (`recreateEnumConvertor`,
//! `drizzle-kit/src/dialects/postgres/convertor.ts:765`).
//!
//! Unlike in Drizzle, SQL that casts to such an enum is also taken out of its way: Postgres does
//! not drop a type that a view, a check, an index, a generated column or a default uses.

use crate::alter_column::{drop_default, enum_to_text, gets_new_type, set_default, text_to_enum};
use crate::change_sql::drop_enum;
use crate::create_sql::create_enum;
use crate::dependencies::casts_to_enum;
use crate::differences::find_same;
use crate::entity::{ColumnEntity, Entity, EnumEntity};
use crate::quoting::{name_in_schema, text_literal};
use crate::recreated_columns::RecreatedColumns;

/// Whether `new` has every label of `old`, in the same order.
pub(crate) fn only_adds_labels(old: &EnumEntity, new: &EnumEntity) -> bool {
    let mut new_labels = new.values.iter();
    (old.values.iter()).all(|old_label| new_labels.any(|label| label == old_label))
}

/// The statements that add the new labels, each before the next old one.
pub(crate) fn add_labels(old: &EnumEntity, new: &EnumEntity) -> Vec<String> {
    let name = name_in_schema(&new.schema, &new.name);
    let is_old = |label: &&String| old.values.contains(label);

    let mut statements = Vec::new();
    for (position, label) in new.values.iter().enumerate() {
        if is_old(&label) {
            continue;
        }
        let place = match new.values.iter().skip(position + 1).find(is_old) {
            Some(next) => format!(" BEFORE {}", text_literal(next)),
            None => String::new(),
        };
        let label = text_literal(label);
        statements.push(format!("ALTER TYPE {name} ADD VALUE {label}{place};"));
    }
    statements
}

/// The enums that a migration creates again.
pub(crate) struct ReplacedEnums<'a> {
    /// With their new labels.
    enums: Vec<&'a EnumEntity>,
    /// Each of them that is renamed, or whose Postgres schema is, with its old names, because
    /// the SQL of the last migration still has them.
    before_renames: Vec<EnumEntity>,
    /// The columns that have such an enum before the migration and still exist after it,
    /// as pairs of old and new.
    columns: Vec<(&'a ColumnEntity, &'a ColumnEntity)>,
    /// The same for the columns of another type whose old default casts to such an enum.
    defaults: Vec<(&'a ColumnEntity, &'a ColumnEntity)>,
}

impl<'a> ReplacedEnums<'a> {
    /// `changed` is what differs between `previous` and `current`. `renames` are pairs of old
    /// and new.
    pub(crate) fn new(
        previous: &'a [Entity],
        current: &'a [Entity],
        changed: &[(&'a Entity, &'a Entity)],
        renames: &'a [(Entity, Entity)],
    ) -> Self {
        let mut replaced = Self {
            enums: Vec::new(),
            before_renames: Vec::new(),
            columns: Vec::new(),
            defaults: Vec::new(),
        };
        for (old, new) in changed {
            if let (Entity::Enum(old), Entity::Enum(new)) = (old, new)
                && !only_adds_labels(old, new)
            {
                replaced.enums.push(new);
            }
        }
        replaced.before_renames = (replaced.enums.iter())
            .filter_map(|it| before_renames(it, renames))
            .collect();
        for entity in previous {
            let (Entity::Column(old), Some(Entity::Column(new))) =
                (entity, find_same(current, entity))
            else {
                continue;
            };
            if replaced.has_type_of(old) {
                replaced.columns.push((old, new));
            } else if old.default.is_some() && replaced.are_named_in(entity) {
                replaced.defaults.push((old, new));
            }
        }
        replaced
    }

    /// Forgets the columns that are dropped and added again, which nothing converts.
    pub(crate) fn leave_out(&mut self, recreated_columns: &RecreatedColumns<'_>) {
        let is_recreated = |column: &ColumnEntity| {
            recreated_columns
                .iter()
                .any(|recreated| recreated == column)
        };
        self.columns.retain(|(old, _)| !is_recreated(old));
        self.defaults.retain(|(old, _)| !is_recreated(old));
    }

    pub(crate) fn has_type_of(&self, column: &ColumnEntity) -> bool {
        self.enums.iter().any(|it| it.is_type_of(column))
    }

    /// The enums, and each renamed one of them once more with its old names.
    pub(crate) fn with_old_names(&self) -> impl Iterator<Item = &EnumEntity> {
        self.enums.iter().copied().chain(&self.before_renames)
    }

    /// Whether the SQL of `entity` casts to such an enum.
    fn are_named_in(&self, entity: &Entity) -> bool {
        self.with_old_names().any(|it| casts_to_enum(entity, it))
    }

    /// Whether `entity` is a column of such an enum, or has SQL that casts to it.
    pub(crate) fn are_used_by(&self, entity: &Entity) -> bool {
        matches!(entity, Entity::Column(column) if self.has_type_of(column))
            || self.are_named_in(entity)
    }

    /// The columns that have such an enum before the migration and still exist after it.
    pub(crate) fn columns(&self) -> impl Iterator<Item = &'a ColumnEntity> {
        self.columns.iter().map(|(old, _)| *old)
    }

    /// The statements that create the enums again. A column that also gets another type
    /// stays a text.
    pub(crate) fn statements(&self) -> Vec<String> {
        let mut statements: Vec<String> = (self.defaults.iter())
            .map(|(old, _)| drop_default(old))
            .collect();
        for replaced in &self.enums {
            let columns = || (self.columns.iter()).filter(|(old, _)| replaced.is_type_of(old));
            statements.extend(columns().flat_map(|(old, _)| enum_to_text(old)));
            statements.push(drop_enum(replaced));
            statements.push(create_enum(replaced));
            let keep_the_enum = columns().filter(|(old, new)| !gets_new_type(old, new));
            statements.extend(keep_the_enum.flat_map(|(_, new)| text_to_enum(new)));
        }
        for (old, new) in &self.defaults {
            if let Some(default) = &new.default
                && !gets_new_type(old, new)
            {
                statements.push(set_default(new, default));
            }
        }
        statements
    }

    /// `old` as it is after [`statements`](Self::statements), for what else changes in the
    /// column. One that stays a text keeps its old type here, because the cast from the old
    /// enum to the next type works for a text too.
    pub(crate) fn column_after(&self, old: &ColumnEntity, new: &ColumnEntity) -> ColumnEntity {
        let mut column = old.clone();
        let lost_its_default = self.defaults.iter().any(|(it, _)| *it == old);
        if self.has_type_of(old) || lost_its_default {
            column.default = if gets_new_type(old, new) {
                None
            } else {
                new.default.clone()
            };
        }
        column
    }
}

/// `it` with the name and the Postgres schema that it had before `renames`, when one of them
/// renames it or its schema.
fn before_renames(it: &EnumEntity, renames: &[(Entity, Entity)]) -> Option<EnumEntity> {
    let mut old = it.clone();
    for rename in renames {
        if let (Entity::Enum(before), Entity::Enum(after)) = rename
            && after.schema == it.schema
            && after.name == it.name
        {
            old.clone_from(before);
        }
    }
    // A schema is renamed before its enums, so `old` has the new name of its schema.
    for rename in renames {
        if let (Entity::Schema(before), Entity::Schema(after)) = rename
            && after.name == old.schema
        {
            old.schema.clone_from(&before.name);
        }
    }
    (old.schema != it.schema || old.name != it.name).then_some(old)
}
