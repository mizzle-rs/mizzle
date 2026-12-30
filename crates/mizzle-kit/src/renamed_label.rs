//! [`RenamedLabel`]: a label of an enum that has a new name. A label is not an [`Entity`],
//! but a text in its enum and in the defaults of the columns that have the enum.

use crate::RenameError;
use crate::entity::{Entity, EnumEntity};
use crate::quoting::text_literal;

pub(crate) struct RenamedLabel {
    /// The schema and the name of the enum after its own rename.
    pub(crate) enum_schema: String,
    pub(crate) enum_name: String,
    pub(crate) old: String,
    pub(crate) new: String,
}

impl RenamedLabel {
    /// Finds the enum that `previous` has with the label `from`, such as
    /// `public.status.placed`, and `current` with the label `to` instead. `to` is only the
    /// label, or has the enum in front too, as in the file.
    ///
    /// Whole names are compared, because a label can hold a dot.
    pub(crate) fn find(
        previous: &[Entity],
        current: &[Entity],
        from: &str,
        to: &str,
    ) -> Result<Self, RenameError> {
        let kind = "label";
        let old = enums(previous).find_map(|it| {
            let label = (it.values.iter()).find(|label| full_name(it, label) == from)?;
            Some((it, label))
        });
        let Some((old_enum, old_label)) = old else {
            let from = from.to_owned();
            return Err(RenameError::UnknownOldName { kind, from });
        };

        // An enum that is gone has no new label.
        let labels: &[String] = enums(current)
            .find(|it| it.schema == old_enum.schema && it.name == old_enum.name)
            .map_or(&[], |it| &it.values);
        if labels.contains(old_label) {
            let from = from.to_owned();
            return Err(RenameError::OldNameInUse { kind, from });
        }

        let is_new = |label: &&String| !old_enum.values.contains(label);
        let has_the_name = |label: &&String| *label == to || full_name(old_enum, label) == to;
        let Some(new_label) = labels.iter().filter(is_new).find(has_the_name) else {
            let (from, to) = (from.to_owned(), to.to_owned());
            return Err(RenameError::UnknownNewName { kind, from, to });
        };
        Ok(Self {
            enum_schema: old_enum.schema.clone(),
            enum_name: old_enum.name.clone(),
            old: old_label.clone(),
            new: new_label.clone(),
        })
    }

    pub(crate) fn is_of(&self, it: &EnumEntity) -> bool {
        it.schema == self.enum_schema && it.name == self.enum_name
    }

    /// Changes the label in `entity`, when it is the enum or a column of it with the label
    /// as its default. Postgres changes such a default itself.
    ///
    /// Any other SQL stays: the default of an array is set again, and a check or an index is
    /// created again.
    pub(crate) fn rename_in(&self, entity: &mut Entity) {
        match entity {
            Entity::Enum(it) if self.is_of(it) => {
                for label in it.values.iter_mut().filter(|label| **label == self.old) {
                    label.clone_from(&self.new);
                }
            }
            Entity::Column(it)
                if it.type_schema.as_ref() == Some(&self.enum_schema)
                    && it.sql_type == self.enum_name
                    && it.default == Some(text_literal(&self.old)) =>
            {
                it.default = Some(text_literal(&self.new));
            }
            _ => {}
        }
    }

    /// The rename as the file has it, `public.status.placed->public.status.ordered`.
    pub(crate) fn text(&self) -> String {
        let (schema, name) = (&self.enum_schema, &self.enum_name);
        let (old, new) = (&self.old, &self.new);
        format!("{schema}.{name}.{old}->{schema}.{name}.{new}")
    }
}

/// The labels of `old`, but with the new labels of `new` in their places. `renamed` is `old`
/// after the renames of its labels, which the result does not have yet.
pub(crate) fn with_new_labels(
    old: &EnumEntity,
    renamed: &EnumEntity,
    new: &EnumEntity,
) -> Vec<String> {
    let old_label = |label: &String| {
        let mut pairs = old.values.iter().zip(&renamed.values);
        let (old_label, _) = pairs.find(|(_, renamed)| *renamed == label)?;
        Some(old_label.clone())
    };
    (new.values.iter())
        .map(|label| old_label(label).unwrap_or_else(|| label.clone()))
        .collect()
}

fn enums(entities: &[Entity]) -> impl Iterator<Item = &EnumEntity> {
    entities.iter().filter_map(|entity| match entity {
        Entity::Enum(it) => Some(it),
        _ => None,
    })
}

fn full_name(of: &EnumEntity, label: &str) -> String {
    format!("{}.{}.{label}", of.schema, of.name)
}
