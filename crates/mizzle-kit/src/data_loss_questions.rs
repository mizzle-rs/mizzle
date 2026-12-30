//! The questions that `generate` prints when a migration can lose data: whether something
//! that is gone has a new name, and whether the loss is intended.

use crate::data_loss::{Cause, Confirmation, DataLoss};
use crate::differences::missing_in;
use crate::entity::Entity;
use crate::renamed_entities::{RenamedEntities, can_become, new_name};

/// One text for each loss that no confirmation accepts, with the arguments that answer
/// it. The list is empty when there is nothing to ask.
pub(crate) fn data_loss_questions(
    previous: &RenamedEntities,
    current: &[Entity],
    losses: &[DataLoss],
    confirmations: &[Confirmation],
) -> Vec<String> {
    let is_confirmed = |loss: &DataLoss| confirmations.iter().any(|it| it.accepts(loss));
    let new = missing_in(&previous.entities, current);
    let has_new_schema = new.iter().any(|new| matches!(new, Entity::Schema(_)));

    // A removed schema that can have a new name is one question for all its tables and
    // sequences, unless the user already answers for one of them. One that only had enums
    // loses nothing.
    let is_asked_as_a_whole = |schema: &str| {
        let parts: Vec<&DataLoss> = (losses.iter())
            .filter(|loss| loss.is_part_of(schema))
            .collect();
        has_new_schema
            && !parts.is_empty()
            && !moves_a_part_of(schema, previous)
            && !parts.into_iter().any(is_confirmed)
    };
    let asked_schemas: Vec<&Entity> = missing_in(current, &previous.entities)
        .into_iter()
        .filter(|entity| matches!(entity, Entity::Schema(_)) && is_asked_as_a_whole(entity.name()))
        .collect();

    let mut questions = Vec::new();
    for schema in &asked_schemas {
        questions.push(question_about_removed(schema, &new));
    }
    for loss in losses {
        let is_asked = asked_schemas
            .iter()
            .any(|schema| loss.is_part_of(schema.name()));
        if is_asked || is_confirmed(loss) {
            continue;
        }
        questions.push(match &loss.cause {
            Cause::RemovedTable { .. } | Cause::RemovedColumn | Cause::RemovedSequence { .. } => {
                question_about_removed(&loss.entity, &new)
            }
            Cause::NewType { old, new } => format!(
                "{} changes from `{old}` to `{new}`, which can cut or change its values:\
                 \n  if intended: {}",
                loss.entity,
                Confirmation::of(&loss.entity)
            ),
            Cause::BecomesGenerated => format!(
                "{} becomes a generated column, which replaces its values:\
                 \n  if intended: {}",
                loss.entity,
                Confirmation::of(&loss.entity)
            ),
        });
    }
    questions
}

/// Whether the user renames a table or a sequence of `schema`.
fn moves_a_part_of(schema: &str, previous: &RenamedEntities) -> bool {
    (previous.renames.iter()).any(|(old, _)| {
        matches!(old, Entity::Table(_) | Entity::Sequence(_)) && old.schema() == Some(schema)
    })
}

/// `new` is everything that the migration creates.
fn question_about_removed(old: &Entity, new: &[&Entity]) -> String {
    let mut question = format!("{old} is gone:");
    for new in new.iter().filter(|new| can_become(old, new)) {
        let (kind, from, to) = (old.kind(), old.full_name(), new_name(old, new));
        question.push_str(&format!("\n  if renamed: --rename {kind} {from} {to}"));
    }
    question.push_str(&format!("\n  if deleted: {}", Confirmation::of(old)));
    question
}
