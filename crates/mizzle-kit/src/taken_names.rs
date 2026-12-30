//! Finds something new whose name is taken. For a primary key or a unique constraint Postgres
//! then creates `users_pkey1` in place of `users_pkey` without an error, and the snapshot has a
//! name that does not exist. Anything else it refuses, but only when the migration runs.
//!
//! It happens when an enum becomes a table of the same name, and after a rename: when `users`
//! became `accounts`, the key of `accounts` is still `users_pkey`, and the sequence of its
//! identity column is still `users_id_seq`.

use crate::differences::find_same;
use crate::entity::{ColumnEntity, Entity, IdentityEntity, IdentityType};

/// One text for each new entity whose name is taken. `previous` is the last migration before the
/// renames, and `renamed` the same after them.
pub(crate) fn taken_names(
    previous: &[Entity],
    renamed: &[Entity],
    current: &[Entity],
) -> Vec<String> {
    let mut taken = Vec::new();
    for new in current {
        let Some(how_to_name) = how_to_name(new) else {
            continue;
        };
        if !is_new(new, renamed) {
            continue;
        }
        let has_the_name = |other: &&Entity| !other.is_same(new) && other.shares_name_with(new);
        let mut holder = current.iter().find(has_the_name);
        if holder.is_none() {
            // An enum is renamed before anything can take its old name, and a sequence before
            // anything but another sequence can.
            let is_renamed_first = |old: &&Entity| match old {
                Entity::Enum(_) => true,
                Entity::Sequence(_) => !matches!(new, Entity::Sequence(_)),
                _ => false,
            };
            let mut others = (previous
                .iter()
                .filter(|old| !is_renamed_first(old))
                .chain(renamed))
            .filter(|other| is_created_before_drop(new, other, renamed));
            holder = others.find(has_the_name);
        }
        if let Some(holder) = holder {
            let (new, holder) = (description(new), description(holder));
            taken.push(format!(
                "{new}: {holder} has this name. Use `{how_to_name}`"
            ));
        }
    }
    taken
}

/// How the schema names `entity`, or `None` for one that is not checked.
fn how_to_name(entity: &Entity) -> Option<&'static str> {
    match entity {
        Entity::PrimaryKey(_) => Some("define(..).primary_key_name(\"..\")"),
        Entity::UniqueConstraint(_) => Some("UniqueConstraint::on(..).name(\"..\")"),
        Entity::Sequence(_) => Some("Sequence::new(\"..\")"),
        Entity::Column(column) => Some(match column.identity.as_ref()?.identity_type {
            IdentityType::Always => "generated_always_as_identity(name = \"..\")",
            IdentityType::ByDefault => "generated_by_default_as_identity(name = \"..\")",
        }),
        Entity::Table(_) | Entity::View(_) => Some("#[table(name = \"..\")]"),
        Entity::Enum(_) => Some("#[pg_enum(name = \"..\")]"),
        Entity::Index(_) => Some("Index::on(..).name(\"..\")"),
        Entity::Schema(_) | Entity::ForeignKey(_) | Entity::Check(_) => None,
    }
}

/// A column can be older than its identity.
fn is_new(entity: &Entity, renamed: &[Entity]) -> bool {
    match find_same(renamed, entity) {
        Some(Entity::Column(old)) => old.identity.is_none(),
        Some(_) => false,
        None => true,
    }
}

/// Whether the migration creates `new` before it drops `old` or moves it to another schema. The
/// order is that of `statements/step.rs`.
fn is_created_before_drop(new: &Entity, old: &Entity, renamed: &[Entity]) -> bool {
    match (new, old) {
        // Views are dropped before anything is created.
        (_, Entity::View(_)) => false,
        // Enums and sequences are dropped last.
        (_, Entity::Enum(_) | Entity::Sequence(_)) => true,
        // These are created before the old tables or, for a column, the old columns are dropped.
        (Entity::Enum(_) | Entity::Sequence(_) | Entity::Table(_) | Entity::Column(_), _) => true,
        // `create table` has the constraints of a new table in it.
        (Entity::PrimaryKey(_) | Entity::UniqueConstraint(_), _) => is_in_new_table(new, renamed),
        _ => false,
    }
}

fn is_in_new_table(entity: &Entity, renamed: &[Entity]) -> bool {
    let is_its_table = |other: &Entity| match other {
        Entity::Table(table) => entity.belongs_to(&table.schema, &table.name),
        _ => false,
    };
    !renamed.iter().any(is_its_table)
}

/// `entity` in the error message. A column stands for the sequence of its identity.
fn description(entity: &Entity) -> String {
    match entity {
        Entity::Column(ColumnEntity {
            identity: Some(IdentityEntity { name, .. }),
            ..
        }) => format!("the sequence `{name}` of {entity}"),
        _ => entity.to_string(),
    }
}
