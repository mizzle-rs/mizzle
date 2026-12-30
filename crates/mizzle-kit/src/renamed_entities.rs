//! [`RenamedEntities`]: the entities of the last migration, with the renames of the user.
//!
//! The renames are applied before the entities are compared with the schema, as drizzle-kit does
//! (`drizzle-kit/src/dialects/postgres/diff.ts:104`). After that nothing is gone, and the
//! comparison finds only the other changes.

use crate::differences::find_same;
use crate::entity::Entity;
use crate::rename::{Rename, RenameError, RenamedKind};
use crate::renamed_label::RenamedLabel;

/// The entities of the last migration, with the renames applied to them.
pub(crate) struct RenamedEntities {
    pub(crate) entities: Vec<Entity>,
    /// Each renamed entity, before and after, in the order in which they were renamed.
    /// Before an enum, a sequence, a table or a view is renamed it has the new name of its
    /// schema.
    pub(crate) renames: Vec<(Entity, Entity)>,
    pub(crate) labels: Vec<RenamedLabel>,
}

impl RenamedEntities {
    pub(crate) fn new(
        previous: &[Entity],
        current: &[Entity],
        renames: &[Rename],
    ) -> Result<Self, RenameError> {
        let mut renamed = Self {
            entities: previous.to_vec(),
            renames: Vec::new(),
            labels: Vec::new(),
        };
        for kind in RenamedKind::IN_ORDER {
            for rename in renames.iter().filter(|rename| rename.kind == kind) {
                renamed.apply(rename, current)?;
            }
        }
        Ok(renamed)
    }

    /// Reads the renames back from the file. A text there does not say what it renames,
    /// so it is tried as every kind. A name can hold `->` too, so each one can be the arrow.
    pub(crate) fn from_file(previous: &[Entity], current: &[Entity], texts: &[String]) -> Self {
        let mut renamed = Self {
            entities: previous.to_vec(),
            renames: Vec::new(),
            labels: Vec::new(),
        };
        for kind in RenamedKind::IN_ORDER {
            for (from, to) in texts.iter().flat_map(|text| splits_at_arrows(text)) {
                // An error means that it is of another kind, or split at the wrong arrow.
                let _ = renamed.apply(&Rename::new(kind, from, to), current);
            }
        }
        renamed
    }

    /// The renames as Drizzle writes them into the file, `public.users->public.accounts`.
    pub(crate) fn texts(&self) -> Vec<String> {
        let entities = (self.renames.iter())
            .map(|(old, new)| format!("{}->{}", old.full_name(), new.full_name()));
        let labels = self.labels.iter().map(RenamedLabel::text);
        entities.chain(labels).collect()
    }

    /// Fails when `read_back`, which has the renames from the file, renames a column that
    /// these ones do not. The values of two columns would be mixed then.
    pub(crate) fn refuse_other_columns(&self, read_back: &Self) -> Result<(), RenameError> {
        let is_named = |column: &Entity| self.renames.iter().any(|(old, _)| old.is_same(column));
        for (old, new) in &read_back.renames {
            if matches!(old, Entity::Column(_)) && !is_named(old) {
                return Err(RenameError::AlsoRenamesColumn {
                    from: old.full_name(),
                    to: new.full_name(),
                });
            }
        }
        Ok(())
    }

    fn apply(&mut self, rename: &Rename, current: &[Entity]) -> Result<(), RenameError> {
        if rename.kind == RenamedKind::Label {
            return self.apply_to_label(rename, current);
        }
        let kind = rename.kind.as_str();
        let from = rename.from.clone();
        let is_old = |entity: &&Entity| rename.kind.has(entity) && entity.full_name() == from;
        let Some(old) = self.entities.iter().find(is_old).cloned() else {
            return Err(RenameError::UnknownOldName { kind, from });
        };
        if find_same(current, &old).is_some() {
            return Err(RenameError::OldNameInUse { kind, from });
        }

        let is_new = |entity: &&Entity| find_same(&self.entities, entity).is_none();
        let can_be_new = |entity: &&Entity| can_become(&old, entity);
        let has_the_name =
            |entity: &&Entity| [new_name(&old, entity), entity.full_name()].contains(&rename.to);
        let Some(new) = current
            .iter()
            .filter(is_new)
            .filter(can_be_new)
            .find(has_the_name)
        else {
            let to = rename.to.clone();
            return Err(RenameError::UnknownNewName { kind, from, to });
        };

        for entity in &mut self.entities {
            rename_in(entity, &old, new);
        }
        self.renames.push((old, new.clone()));
        Ok(())
    }

    fn apply_to_label(&mut self, rename: &Rename, current: &[Entity]) -> Result<(), RenameError> {
        let label = RenamedLabel::find(&self.entities, current, &rename.from, &rename.to)?;
        for entity in &mut self.entities {
            label.rename_in(entity);
        }
        self.labels.push(label);
        Ok(())
    }
}

/// What stands before and after each `->` in `text`.
fn splits_at_arrows(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.match_indices("->")
        .map(|(position, arrow)| (&text[..position], &text[position + arrow.len()..]))
}

/// Whether a rename can turn `old` into `new`. An enum, a sequence, a table or a view can get
/// another schema, but a column, a constraint or an index stays in its table.
pub(crate) fn can_become(old: &Entity, new: &Entity) -> bool {
    old.kind() == new.kind() && old.table() == new.table()
}

/// The short form of the new name in a rename: it has its schema in front only when that is
/// another one.
pub(crate) fn new_name(old: &Entity, new: &Entity) -> String {
    if old.schema() == new.schema() {
        new.name().to_owned()
    } else {
        new.full_name()
    }
}

/// Changes the name of `old` in `entity`, which is `old`, belongs to it or uses it.
/// The text of an expression or a query stays: the index, the check or the view is created
/// again then.
fn rename_in(entity: &mut Entity, old: &Entity, new: &Entity) {
    if entity.is_same(old) {
        let (schema, name) = entity.schema_and_name_mut();
        new.name().clone_into(name);
        if let (Some(schema), Some(new_schema)) = (schema, new.schema()) {
            new_schema.clone_into(schema);
        }
        return;
    }
    match (old, new) {
        (Entity::Schema(old), Entity::Schema(new)) => {
            rename_schema_in(entity, &old.name, &new.name);
        }
        (Entity::Enum(old), Entity::Enum(new)) => {
            if let Entity::Column(column) = entity
                && old.is_type_of(column)
            {
                column.type_schema = Some(new.schema.clone());
                column.sql_type.clone_from(&new.name);
            }
        }
        (Entity::Table(old), Entity::Table(new)) => {
            for (schema, table) in tables_in(entity) {
                if *schema == old.schema && *table == old.name {
                    schema.clone_from(&new.schema);
                    table.clone_from(&new.name);
                }
            }
        }
        (Entity::Column(old), Entity::Column(new)) => {
            for column in columns_in(entity, &old.schema, &old.table) {
                if *column == old.name {
                    column.clone_from(&new.name);
                }
            }
        }
        // Only SQL names the others.
        _ => {}
    }
}

/// `entity` can be in the schema, have an enum of it as its type, or reference a table of it.
fn rename_schema_in(entity: &mut Entity, old: &str, new: &str) {
    let rename = |schema: Option<&mut String>| {
        if let Some(schema) = schema
            && schema == old
        {
            new.clone_into(schema);
        }
    };
    let (own_schema, _) = entity.schema_and_name_mut();
    rename(own_schema);
    match entity {
        Entity::Column(it) => rename(it.type_schema.as_mut()),
        Entity::ForeignKey(it) => rename(Some(&mut it.schema_to)),
        _ => {}
    }
}

/// The schema and the name of every table that `entity` belongs to or references.
fn tables_in(entity: &mut Entity) -> Vec<(&mut String, &mut String)> {
    match entity {
        Entity::Column(it) => vec![(&mut it.schema, &mut it.table)],
        Entity::Index(it) => vec![(&mut it.schema, &mut it.table)],
        Entity::ForeignKey(it) => vec![
            (&mut it.schema, &mut it.table),
            (&mut it.schema_to, &mut it.table_to),
        ],
        Entity::PrimaryKey(it) => vec![(&mut it.schema, &mut it.table)],
        Entity::UniqueConstraint(it) => vec![(&mut it.schema, &mut it.table)],
        Entity::Check(it) => vec![(&mut it.schema, &mut it.table)],
        Entity::Schema(_)
        | Entity::Enum(_)
        | Entity::Table(_)
        | Entity::Sequence(_)
        | Entity::View(_) => Vec::new(),
    }
}

/// The name of every column of one table that an index or a constraint has.
fn columns_in<'a>(entity: &'a mut Entity, schema: &str, table: &str) -> Vec<&'a mut String> {
    let is_in_table = entity.belongs_to(schema, table);
    match entity {
        // It can reference the table without belonging to it.
        Entity::ForeignKey(it) => {
            let references_table = it.schema_to == schema && it.table_to == table;
            let mut columns = Vec::new();
            if is_in_table {
                columns.extend(&mut it.columns);
            }
            if references_table {
                columns.extend(&mut it.columns_to);
            }
            columns
        }
        Entity::Index(it) if is_in_table => {
            it.columns.iter_mut().map(|key| &mut key.value).collect()
        }
        Entity::PrimaryKey(it) if is_in_table => it.columns.iter_mut().collect(),
        Entity::UniqueConstraint(it) if is_in_table => it.columns.iter_mut().collect(),
        _ => Vec::new(),
    }
}
