//! What two git branches cannot both do. Each function here is one rule, and gives one text for
//! each conflict that it finds.
//!
//! One database can run a migration of the other branch between any two of this one, so each
//! migration counts, also one that a later migration of its branch undoes. Only for two keys on
//! the same columns the ends count, because Postgres allows them and the schema does not.

use super::{Branch, Change, changes};
use crate::Snapshot;
use crate::change_sql::{drop_column, drop_constraint, drop_index};
use crate::dependencies::{
    casts_to_enum, has_label, is_dropped_with, needs, uses_column, uses_enum_or_sequence,
    uses_in_expression,
};
use crate::differences::find_same;
use crate::entity::{Entity, EnumEntity};
use crate::names_in_sql::mentions;
use crate::replaced_enums::only_adds_labels;
use crate::views::{drop_view, reads};

/// Every conflict of two branches that both started at `base`.
pub(super) fn conflicts(base: &[Entity], ours: &Branch<'_>, theirs: &Branch<'_>) -> Vec<String> {
    let mut found = changed_in_both(&ours.changes, &theirs.changes);
    found.extend(one_name_for_two(&ours.changes, &theirs.changes));
    found.extend(keys_on_the_same_columns(
        &changes(base, ours.end),
        &changes(base, theirs.end),
    ));
    for (branch, other) in [(ours, theirs), (theirs, ours)] {
        found.extend(replaced_enums(&branch.changes, &other.changes));
        found.extend(renamed_labels(branch, &other.changes));
        found.extend(removed(&branch.changes, &other.changes));
        found.extend(nullable_columns_of_a_key(&branch.changes, &other.changes));
        found.extend(generated_columns_of_another(
            &branch.changes,
            &other.changes,
        ));
    }

    // Several migrations of a branch can change the same thing.
    let mut conflicts: Vec<String> = Vec::new();
    for conflict in found {
        if !conflicts.contains(&conflict) {
            conflicts.push(conflict);
        }
    }
    for entity in [dropped_by(theirs, ours), dropped_by(ours, theirs)].concat() {
        // One line is enough, also when another rule names it or both branches drop it.
        let entity = entity.to_string();
        if !conflicts.iter().any(|conflict| conflict.contains(&entity)) {
            conflicts.push(format!("{entity}, which the other branch has to drop"));
        }
    }
    conflicts
}

fn is_changed(changes: &[Change<'_>], entity: &Entity) -> bool {
    changes.iter().any(|change| change.entity.is_same(entity))
}

/// What both branches changed, also in the same way: the second `add column` fails. A table
/// stands for its columns, indexes and constraints.
fn changed_in_both(ours: &[Change<'_>], theirs: &[Change<'_>]) -> Vec<String> {
    let in_both: Vec<&Entity> = (ours.iter())
        .map(|our| our.entity)
        .filter(|entity| is_changed(theirs, entity))
        .collect();
    let is_in_listed_table = |entity: &Entity| {
        in_both.iter().any(|listed| {
            matches!(listed, Entity::Table(table) if entity.belongs_to(&table.schema, &table.name))
        })
    };
    (in_both.iter())
        .filter(|entity| !is_in_listed_table(entity))
        .map(|entity| format!("{entity}, which both branches changed"))
        .collect()
}

/// Two things that Postgres does not keep under one name, such as a table and a view.
fn one_name_for_two(ours: &[Change<'_>], theirs: &[Change<'_>]) -> Vec<String> {
    let mut conflicts = Vec::new();
    for Change { entity: our, .. } in ours {
        if is_changed(theirs, our) {
            continue;
        }
        for Change { entity: their, .. } in theirs {
            if their.shares_name_with(our) {
                conflicts.push(format!("{our} and {their}, which have the same name"));
            }
        }
    }
    conflicts
}

/// The unique constraints of one branch on the columns of a primary key or a unique constraint of
/// the other one. A schema with both is refused, so no code could fit the merge.
fn keys_on_the_same_columns(ours: &[Change<'_>], theirs: &[Change<'_>]) -> Vec<String> {
    let mut conflicts = Vec::new();
    for our in ours.iter().filter_map(|change| change.after) {
        for their in theirs.iter().filter_map(|change| change.after) {
            let has_same_columns = match (our, their) {
                (Entity::UniqueConstraint(our), Entity::UniqueConstraint(their)) => {
                    our.repeats(their)
                }
                (Entity::UniqueConstraint(unique), Entity::PrimaryKey(key))
                | (Entity::PrimaryKey(key), Entity::UniqueConstraint(unique)) => {
                    unique.repeats_key(key)
                }
                _ => false,
            };
            // Two of one name are in the rules above.
            if has_same_columns && !our.shares_name_with(their) {
                conflicts.push(format!("{our} and {their}, on the same columns"));
            }
        }
    }
    conflicts
}

/// The enums that lost a label or have them in another order in one branch, each with a column
/// of it that the other branch changed, or one whose default casts to it. The first branch creates
/// the enum again and converts the columns that it knows, so it fails on a database where the
/// second one ran before, or undoes its change. Or it renames the label, which a default of the
/// second one can still have.
fn replaced_enums(changes: &[Change<'_>], others: &[Change<'_>]) -> Vec<String> {
    let mut conflicts = Vec::new();
    for change in changes {
        let (Some(Entity::Enum(old)), Some(Entity::Enum(new))) = (change.before, change.after)
        else {
            continue;
        };
        if only_adds_labels(old, new) {
            continue;
        }
        let uses_the_enum = |entity: &Entity| match entity {
            Entity::Column(column) => new.is_type_of(column) || casts_to_enum(entity, new),
            _ => false,
        };
        for other in others {
            if other.before.is_some_and(uses_the_enum) || other.after.is_some_and(uses_the_enum) {
                conflicts.push(label_conflict(change.entity, other.entity));
            }
        }
    }
    conflicts
}

/// The enums whose label a migration of `branch` renames, each with what the other branch added
/// or changed and whose SQL has the old label. Postgres refuses that where the rename ran first.
fn renamed_labels(branch: &Branch<'_>, others: &[Change<'_>]) -> Vec<String> {
    let new_in_other: Vec<&Entity> = others.iter().filter_map(|other| other.after).collect();
    let mut conflicts = Vec::new();
    for (before, after) in &branch.migrations {
        let (renamed, _) = after.compared_with(before);
        let mut known: Vec<&Entity> = renamed.entities.iter().collect();
        known.extend(&new_in_other);
        for label in &renamed.labels {
            let is_its_enum =
                |entity: &&Entity| matches!(entity, Entity::Enum(it) if label.is_of(it));
            let Some(changed_enum @ Entity::Enum(it)) = renamed.entities.iter().find(is_its_enum)
            else {
                continue;
            };
            for new in &new_in_other {
                if has_label(new, &label.old) && can_have_label_of(it, new, &known) {
                    conflicts.push(label_conflict(changed_enum, new));
                }
            }
        }
    }
    conflicts
}

fn label_conflict(changed_enum: &Entity, other: &Entity) -> String {
    format!("{changed_enum}, which has a removed, moved or renamed label, and {other}")
}

/// Whether a text in the SQL of `entity` can be a label of the enum `it`: the SQL casts to the
/// enum, or names a column of `known` that has it. The columns of a view have no types here, so
/// SQL that reads a view of `known` counts too.
fn can_have_label_of(it: &EnumEntity, entity: &Entity, known: &[&Entity]) -> bool {
    let is_named = |used: &&Entity| match used {
        Entity::Column(column) => it.is_type_of(column) && names(entity, used),
        Entity::View(_) => names(entity, used),
        _ => false,
    };
    casts_to_enum(entity, it) || known.iter().any(is_named)
}

/// What a migration of one branch removes or renames, each with what the other branch changed in
/// it (in a Postgres schema or a table, or a column of an enum), and with what the other branch
/// created with its name. A later migration can create the table again, but only as the first
/// branch knows it.
fn removed(changes: &[Change<'_>], others: &[Change<'_>]) -> Vec<String> {
    let mut conflicts = Vec::new();
    for change in changes {
        let removed = change.entity;
        if change.after.is_some()
            || is_changed(others, removed)
            || is_in_removed_table(changes, removed)
        {
            continue;
        }
        for other_change in others {
            let other = other_change.entity;
            let is_in_removed = match (removed, other) {
                (Entity::Schema(schema), _) => other.is_directly_in(&schema.name),
                (Entity::Table(table), _) => other.belongs_to(&table.schema, &table.name),
                (Entity::Enum(it), Entity::Column(column)) => it.is_type_of(column),
                _ => false,
            };
            // What only names it can be dropped before and after it gets another name.
            let names_removed = other_change.after.is_some_and(|new| names(new, removed));
            if (is_in_removed || names_removed) && !is_changed(changes, other) {
                conflicts.push(format!(
                    "{removed}, which is removed or renamed, and {other}"
                ));
            }
        }
    }
    conflicts
}

/// The table stands for its columns, indexes and constraints.
fn is_in_removed_table(changes: &[Change<'_>], entity: &Entity) -> bool {
    changes.iter().any(|change| match change.entity {
        Entity::Table(table) => {
            change.after.is_none() && entity.belongs_to(&table.schema, &table.name)
        }
        _ => false,
    })
}

/// Whether the statement that creates `entity` names `used`, so it fails where `used` is removed
/// or has another name.
fn names(entity: &Entity, used: &Entity) -> bool {
    match (used, entity) {
        (Entity::Table(table), Entity::View(view)) => mentions(&view.definition, &table.name),
        (Entity::Table(_), Entity::ForeignKey(key)) => needs(key, used),
        (Entity::Column(column), Entity::View(view)) => {
            mentions(&view.definition, &column.table) && mentions(&view.definition, &column.name)
        }
        (Entity::Column(column), Entity::ForeignKey(key)) => uses_column(key, column),
        (Entity::Column(column), _) => {
            is_dropped_with(entity, column) || uses_in_expression(entity, column)
        }
        (Entity::Enum(_) | Entity::Sequence(_), _) => uses_enum_or_sequence(entity, used),
        (Entity::View(used), Entity::View(view)) => reads(view, used, &[]),
        _ => false,
    }
}

/// The columns that one branch makes nullable, each with the new or changed primary key of the
/// other branch that has the column. Postgres refuses `DROP NOT NULL` where the key exists.
fn nullable_columns_of_a_key(changes: &[Change<'_>], others: &[Change<'_>]) -> Vec<String> {
    let mut conflicts = Vec::new();
    for change in changes {
        let (Some(Entity::Column(old)), Some(Entity::Column(new))) = (change.before, change.after)
        else {
            continue;
        };
        if !old.not_null || new.not_null {
            continue;
        }
        for other in others {
            if let Some(Entity::PrimaryKey(key)) = other.after
                && other.entity.belongs_to(&new.schema, &new.table)
                && key.columns.contains(&new.name)
            {
                conflicts.push(format!(
                    "{}, which becomes nullable, and {}",
                    change.entity, other.entity
                ));
            }
        }
    }
    conflicts
}

/// The columns that one branch makes generated, each with the new or changed generated column of
/// the other branch that uses it. Postgres refuses a generated column that uses another one.
fn generated_columns_of_another(changes: &[Change<'_>], others: &[Change<'_>]) -> Vec<String> {
    let mut conflicts = Vec::new();
    for change in changes {
        let (Some(Entity::Column(old)), Some(Entity::Column(new))) = (change.before, change.after)
        else {
            continue;
        };
        if old.generated.is_some() || new.generated.is_none() {
            continue;
        }
        for other in others {
            if let Some(user @ Entity::Column(_)) = other.after
                && uses_in_expression(user, new)
            {
                conflicts.push(format!(
                    "{}, which becomes generated, and {user}",
                    change.entity
                ));
            }
        }
    }
    conflicts
}

/// What `other` changes and a migration of `branch` drops, because something that it uses
/// changes. That migration creates it again as `branch` knows it. So it undoes the change of
/// `other` when it runs last, or it fails.
fn dropped_by<'a>(branch: &Branch<'_>, other: &Branch<'a>) -> Vec<&'a Entity> {
    let mut dropped = Vec::new();
    for (before, after) in &other.migrations {
        let changes = changes(before.entities(), after.entities());
        let mut new: Vec<&Entity> = changes.iter().filter_map(|it| it.after).collect();
        new.retain(|entity| drop_statement(entity).is_some());
        for (previous, next) in &branch.migrations {
            // The other branch can have changed them already, or not yet.
            let states = [
                Drops::new((*previous).clone(), next),
                Drops::new(previous.with_entities(&new), &next.with_entities(&new)),
            ];
            for change in &changes {
                if states.iter().any(|drops| drops.has(change.entity)) {
                    dropped.push(change.entity);
                }
            }
        }
    }
    dropped
}

/// What a migration drops, also when it creates it again.
struct Drops {
    previous: Snapshot,
    statements: Vec<String>,
}

impl Drops {
    fn new(previous: Snapshot, next: &Snapshot) -> Self {
        Self {
            statements: next.statements_since(&previous),
            previous,
        }
    }

    /// Whether the migration drops what has the kind and the name of `entity`.
    fn has(&self, entity: &Entity) -> bool {
        let previous = self.previous.entities();
        let Some(entity) = find_same(previous, entity) else {
            return false;
        };
        let has_statement = |sql: String| self.statements.contains(&sql);
        let goes_with = |other: &Entity| {
            matches!(other, Entity::Column(column)
                if is_dropped_with(entity, column) && has_statement(drop_column(column)))
        };
        drop_statement(entity).is_some_and(has_statement) || previous.iter().any(goes_with)
    }
}

/// The statement that drops `entity`, when a migration can drop it and create it again.
fn drop_statement(entity: &Entity) -> Option<String> {
    let constraint =
        |schema: &str, table: &str| Some(drop_constraint(schema, table, entity.name()));
    match entity {
        Entity::View(view) => Some(drop_view(view)),
        Entity::Column(column) if column.generated.is_some() => Some(drop_column(column)),
        Entity::Index(index) => Some(drop_index(index)),
        Entity::ForeignKey(key) => constraint(&key.schema, &key.table),
        Entity::PrimaryKey(key) => constraint(&key.schema, &key.table),
        Entity::UniqueConstraint(unique) => constraint(&unique.schema, &unique.table),
        Entity::Check(check) => constraint(&check.schema, &check.table),
        Entity::Schema(_)
        | Entity::Enum(_)
        | Entity::Table(_)
        | Entity::Column(_)
        | Entity::Sequence(_) => None,
    }
}
