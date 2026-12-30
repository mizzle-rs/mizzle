//! `generate --merge`: the state that several branches of the history make together. A
//! branch is the migrations that somebody wrote on a git branch.
//!
//! Two branches are combined as git combines two versions of a file. Each is compared
//! with the last state that both share, and the changes of both are applied to it. What does not
//! go together is a conflict (`merge/conflicts.rs`).

mod conflicts;

use crate::Snapshot;
use crate::differences::{changed, find_same};
use crate::entity::Entity;
use conflicts::conflicts;

/// What a branch has after the last state that it shares with the other one.
struct Branch<'a> {
    /// Its last state.
    end: &'a [Entity],
    /// The states before and after each of its migrations.
    migrations: Vec<(&'a Snapshot, &'a Snapshot)>,
    /// What each migration changes, and what is different at the end. Only the end shows a
    /// column that stays `not null` after a primary key, which no migration lists.
    changes: Vec<Change<'a>>,
}

impl<'a> Branch<'a> {
    /// `base` is the last state that both branches share.
    fn new(
        base: &'a [Entity],
        end: &'a [Entity],
        migrations: Vec<(&'a Snapshot, &'a Snapshot)>,
    ) -> Self {
        let mut all_changes = changes(base, end);
        for (before, after) in &migrations {
            all_changes.extend(changes(before.entities(), after.entities()));
        }
        Self {
            end,
            migrations,
            changes: all_changes,
        }
    }
}

/// An entity that is new, changed or removed.
struct Change<'a> {
    /// As it is after the change, or before it when it is removed.
    entity: &'a Entity,
    before: Option<&'a Entity>,
    after: Option<&'a Entity>,
}

/// The entities after the migrations of all `ends`, or one text for each conflict.
///
/// `history` has every migration, each one after those that it follows.
pub(crate) fn combined_state(
    history: &[&Snapshot],
    ends: &[&Snapshot],
) -> Result<Vec<Entity>, Vec<String>> {
    let Some((first, others)) = ends.split_first() else {
        return Ok(Vec::new());
    };
    let mut combined = first.entities().to_vec();
    let mut combined_history = history_of(history, first);
    for end in others {
        let (shared, new): (Vec<&Snapshot>, Vec<&Snapshot>) = history_of(history, end)
            .into_iter()
            .partition(|snapshot| contains(&combined_history, snapshot));
        // It is one migration, or several when an earlier merge was done twice.
        let last_shared = combined_state(history, &ends_of(&shared))?;
        let mut ours = combined_history.clone();
        ours.retain(|snapshot| !contains(&shared, snapshot));
        let ours = Branch::new(&last_shared, &combined, with_previous(history, &ours));
        let theirs = Branch::new(&last_shared, end.entities(), with_previous(history, &new));
        combined = combine(&last_shared, &ours, &theirs)?;
        combined_history.extend(new);
    }
    Ok(combined)
}

/// The snapshots that no other one of `history` follows.
pub(crate) fn ends_of<'a>(history: &[&'a Snapshot]) -> Vec<&'a Snapshot> {
    let has_child = |parent: &Snapshot| history.iter().any(|child| child.follows(parent));
    (history.iter().copied())
        .filter(|snapshot| !has_child(snapshot))
        .collect()
}

/// `end` and every snapshot before it.
fn history_of<'a>(history: &[&'a Snapshot], end: &'a Snapshot) -> Vec<&'a Snapshot> {
    let mut found = vec![end];
    // From the newest to the oldest, so a snapshot comes after all that follow it.
    for &snapshot in history.iter().rev() {
        if found.iter().any(|child| child.follows(snapshot)) {
            found.push(snapshot);
        }
    }
    found
}

fn contains(history: &[&Snapshot], snapshot: &Snapshot) -> bool {
    history.iter().any(|other| other.id() == snapshot.id())
}

/// Each of `snapshots` after the one that it follows. An earlier merge is left out, because it
/// follows several and has no SQL. So is a first migration: what it creates is still there at
/// the end of its branch, or a later one changes it.
fn with_previous<'a>(
    history: &[&'a Snapshot],
    snapshots: &[&'a Snapshot],
) -> Vec<(&'a Snapshot, &'a Snapshot)> {
    let mut pairs = Vec::new();
    for &snapshot in snapshots {
        if let [previous_id] = snapshot.prev_ids()
            && let Some(previous) = history.iter().find(|it| it.id() == previous_id)
        {
            pairs.push((*previous, snapshot));
        }
    }
    pairs
}

/// Applies the changes from `base` to `theirs` to `ours`.
fn combine(
    base: &[Entity],
    ours: &Branch<'_>,
    theirs: &Branch<'_>,
) -> Result<Vec<Entity>, Vec<String>> {
    let conflicts = conflicts(base, ours, theirs);
    if !conflicts.is_empty() {
        return Err(conflicts);
    }

    let mut combined = ours.end.to_vec();
    for change in changes(base, theirs.end) {
        combined.retain(|entity| !entity.is_same(change.entity));
        combined.extend(change.after.cloned());
    }
    Ok(combined)
}

fn changes<'a>(before: &'a [Entity], after: &'a [Entity]) -> Vec<Change<'a>> {
    let mut changes = Vec::new();
    for new in after {
        if find_same(before, new).is_none() {
            changes.push(Change {
                entity: new,
                before: None,
                after: Some(new),
            });
        }
    }
    for old in before {
        if find_same(after, old).is_none() {
            changes.push(Change {
                entity: old,
                before: Some(old),
                after: None,
            });
        }
    }
    for (old, new) in changed(before, after) {
        changes.push(Change {
            entity: new,
            before: Some(old),
            after: Some(new),
        });
    }
    changes
}

/// The enums that no column of `state` has, and the Postgres schemas with nothing else in them.
/// After a merge there can be some: each branch removed one use, and still had the other one. No
/// schema in the code has them.
pub(crate) fn unused(state: &[Entity]) -> Vec<&Entity> {
    let is_unused_enum = |entity: &Entity| {
        let Entity::Enum(it) = entity else {
            return false;
        };
        let has_it =
            |other: &Entity| matches!(other, Entity::Column(column) if it.is_type_of(column));
        !state.iter().any(has_it)
    };
    let is_empty_schema = |entity: &Entity| {
        let Entity::Schema(schema) = entity else {
            return false;
        };
        let is_in_it =
            |other: &Entity| other.is_directly_in(&schema.name) && !is_unused_enum(other);
        !state.iter().any(is_in_it)
    };
    (state.iter())
        .filter(|entity| is_unused_enum(entity) || is_empty_schema(entity))
        .collect()
}
