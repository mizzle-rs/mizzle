//! [`DataLoss`]: a change that can lose data, and [`Confirmation`], with which the user
//! accepts it. Drizzle writes such a migration without a word
//! (`docs/review-migrations.md`, "Changes that can lose data").

use core::fmt;

use crate::alter_column::{gets_new_type, set_data_type};
use crate::change_sql::{drop_column, drop_table};
use crate::differences::{changed, missing_in};
use crate::entity::Entity;
use crate::sequence::drop_sequence;
use crate::type_change::keeps_every_value;

/// A table, a column or a sequence that a migration deletes, or a column whose values it can
/// change.
#[derive(Debug)]
pub(crate) struct DataLoss {
    /// The table, the column or the sequence, with the new names of what is renamed around it.
    pub(crate) entity: Entity,
    pub(crate) cause: Cause,
    /// The statement of the migration that loses the data.
    statement: String,
}

#[derive(Debug)]
pub(crate) enum Cause {
    RemovedTable { with_its_schema: bool },
    RemovedColumn,
    RemovedSequence { with_its_schema: bool },
    NewType { old: String, new: String },
    BecomesGenerated,
}

/// Every change from `previous` to `current` that can lose data.
pub(crate) fn data_losses(previous: &[Entity], current: &[Entity]) -> Vec<DataLoss> {
    let removed = missing_in(current, previous);
    let is_schema_removed = |name: &str| {
        (removed.iter())
            .any(|entity| matches!(entity, Entity::Schema(schema) if schema.name == name))
    };

    let mut losses = Vec::new();
    for &entity in &removed {
        let (cause, statement) = match entity {
            Entity::Table(table) => {
                let with_its_schema = is_schema_removed(&table.schema);
                (Cause::RemovedTable { with_its_schema }, drop_table(table))
            }
            Entity::Column(column) => (Cause::RemovedColumn, drop_column(column)),
            Entity::Sequence(sequence) => {
                let with_its_schema = is_schema_removed(&sequence.schema);
                let cause = Cause::RemovedSequence { with_its_schema };
                (cause, drop_sequence(sequence))
            }
            // The others hold no data of their own.
            _ => continue,
        };
        losses.push(DataLoss {
            entity: entity.clone(),
            cause,
            statement,
        });
    }
    for (old, new) in changed(previous, current) {
        let (Entity::Column(old), Entity::Column(new_column)) = (old, new) else {
            continue;
        };
        if new_column.generated.is_some() {
            // Postgres computes the values of a generated column again when it is recreated.
            if old.generated.is_none() {
                losses.push(DataLoss {
                    entity: new.clone(),
                    cause: Cause::BecomesGenerated,
                    statement: drop_column(new_column),
                });
            }
        } else if gets_new_type(old, new_column) && !keeps_every_value(old, new_column) {
            losses.push(DataLoss {
                entity: new.clone(),
                cause: Cause::NewType {
                    old: old.full_type(),
                    new: new_column.full_type(),
                },
                statement: set_data_type(old, new_column),
            });
        }
    }
    losses
}

impl DataLoss {
    /// Whether this is a table or a sequence of `schema`, which is removed with all of them.
    pub(crate) fn is_part_of(&self, schema: &str) -> bool {
        match self.cause {
            Cause::RemovedTable { with_its_schema }
            | Cause::RemovedSequence { with_its_schema } => {
                with_its_schema && self.entity.schema() == Some(schema)
            }
            _ => false,
        }
    }

    /// The comment for the reader of `migration.sql`. It holds no name, because a line
    /// break in a name would end the comment.
    fn comment(&self) -> &'static str {
        match self.cause {
            Cause::RemovedTable { .. } => "-- Data loss: deletes the table with all its rows.\n",
            Cause::RemovedColumn => "-- Data loss: deletes the column with all its values.\n",
            Cause::RemovedSequence { .. } => {
                "-- Data loss: deletes the sequence, and with it the number that comes next.\n"
            }
            Cause::NewType { .. } => {
                "-- Data loss: the new type can cut or change the values of the column.\n"
            }
            Cause::BecomesGenerated => {
                "-- Data loss: deletes the values of the column, which Postgres computes now.\n"
            }
        }
    }
}

/// `statement` of the migration, with a comment above it when it loses data.
pub(crate) fn with_comment(statement: String, losses: &[DataLoss]) -> String {
    match losses.iter().find(|loss| loss.statement == statement) {
        Some(loss) => format!("{}{statement}", loss.comment()),
        None => statement,
    }
}

/// `--confirm-data-loss <kind> <name>`: the user accepts the loss of one thing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Confirmation {
    /// `schema`, `table`, `column` or `sequence`, as [`Entity::kind`].
    pub(crate) kind: &'static str,
    /// The name with the schema and the table in front, as [`Entity::full_name`].
    pub(crate) name: String,
}

impl Confirmation {
    pub(crate) fn of(entity: &Entity) -> Self {
        Self {
            kind: entity.kind(),
            name: entity.full_name(),
        }
    }

    /// A schema stands for all its tables and sequences, but only when it is removed itself.
    pub(crate) fn accepts(&self, loss: &DataLoss) -> bool {
        if self.kind == "schema" {
            loss.is_part_of(&self.name)
        } else {
            *self == Self::of(&loss.entity)
        }
    }
}

/// The argument of `generate`.
impl fmt::Display for Confirmation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "--confirm-data-loss {} {}", self.kind, self.name)
    }
}
