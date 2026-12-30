//! What differs between two lists of entities, for the statements of a migration and as
//! text for an error message.

use crate::entity::{Entity, PrimaryKeyEntity};
use crate::view_options::gets_other_access_method;

/// Every difference, such as ``column `public.users.email` is new``. A new or removed
/// table is one difference: its columns, indexes and constraints are not listed.
pub(crate) fn differences(previous: &[Entity], current: &[Entity]) -> Vec<String> {
    let new = missing_in(previous, current);
    let changed = changed(previous, current);
    let removed = missing_in(current, previous);

    let mut differences = Vec::new();
    differences.extend(new.iter().map(|new| format!("{new} is new")));
    differences.extend(changed.iter().map(|(_, new)| format!("{new} is changed")));
    differences.extend(removed.iter().map(|old| format!("{old} is removed")));
    differences
}

/// What both have, but not the same, as pairs of old and new.
pub(crate) fn changed<'a>(
    previous: &'a [Entity],
    current: &'a [Entity],
) -> Vec<(&'a Entity, &'a Entity)> {
    previous
        .iter()
        .filter_map(|old| Some((old, find_same(current, old)?)))
        .filter(|(old, new)| differs(old, new, current))
        .collect()
}

/// The entity of `entities` with the kind and the name of `entity`.
pub(crate) fn find_same<'a>(entities: &'a [Entity], entity: &Entity) -> Option<&'a Entity> {
    entities.iter().find(|other| other.is_same(entity))
}

pub(crate) fn primary_key<'a>(
    entities: &'a [Entity],
    schema: &str,
    table: &str,
) -> Option<&'a PrimaryKeyEntity> {
    entities.iter().find_map(|entity| match entity {
        Entity::PrimaryKey(key) if key.schema == schema && key.table == table => Some(key),
        _ => None,
    })
}

/// The entities that `others` does not have. When it does not have a table, the
/// table stands for everything that belongs to it.
pub(crate) fn missing_in<'a>(others: &[Entity], entities: &'a [Entity]) -> Vec<&'a Entity> {
    let missing: Vec<&Entity> = (entities.iter())
        .filter(|entity| find_same(others, entity).is_none())
        .collect();
    let is_in_missing_table = |entity: &Entity| {
        missing.iter().any(|missing| {
            matches!(missing, Entity::Table(table) if entity.belongs_to(&table.schema, &table.name))
        })
    };
    (missing.iter().copied())
        .filter(|entity| !is_in_missing_table(entity))
        .collect()
}

/// Whether the database has to change for `old` to become `new`. It does not when a
/// default name is written out, or when `add primary key` makes a column `not null`. A view
/// that exists already has its rows, or got them later, so `with no data` says nothing about it.
fn differs(old: &Entity, new: &Entity, current: &[Entity]) -> bool {
    let mut old = old.clone();
    match (&mut old, new) {
        (Entity::Column(old), Entity::Column(new)) => {
            let key = primary_key(current, &new.schema, &new.table);
            if key.is_some_and(|key| key.columns.contains(&new.name)) {
                old.not_null = new.not_null;
            }
        }
        (Entity::Index(old), Entity::Index(new)) => old.name_explicit = new.name_explicit,
        (Entity::ForeignKey(old), Entity::ForeignKey(new)) => {
            old.name_explicit = new.name_explicit;
        }
        (Entity::PrimaryKey(old), Entity::PrimaryKey(new)) => {
            old.name_explicit = new.name_explicit;
        }
        (Entity::UniqueConstraint(old), Entity::UniqueConstraint(new)) => {
            old.name_explicit = new.name_explicit;
        }
        (Entity::View(old), Entity::View(new)) => {
            old.with_no_data = new.with_no_data;
            if !gets_other_access_method(old, new) {
                old.using.clone_from(&new.using);
            }
        }
        _ => {}
    }
    old != *new
}
