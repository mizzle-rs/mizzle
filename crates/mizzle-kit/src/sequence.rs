//! Sequences that belong to no column: the entry of one in a snapshot, and the SQL that
//! creates, changes and drops it. The same as drizzle-kit
//! (`drizzle-kit/src/dialects/postgres/drizzle.ts:628`, `convertor.ts:803`), except where a
//! comment says so. An identity column has a sequence too, in `identity.rs`.

use mizzle::{Sequence, SequenceOptions};

use crate::entity::SequenceEntity;
use crate::quoting::{name_in_schema, quoted};
use crate::schema_entities::DEFAULT_SCHEMA;

/// How a sequence counts, with the defaults of Postgres written out.
pub(crate) struct Counting {
    pub(crate) increment: i64,
    pub(crate) min_value: i64,
    pub(crate) max_value: i64,
    pub(crate) start_with: i64,
    pub(crate) cache: i64,
    pub(crate) cycle: bool,
}

impl Counting {
    /// `type_min` and `type_max` are the smallest and the largest number of the type.
    pub(crate) fn new(options: &SequenceOptions, type_min: i64, type_max: i64) -> Self {
        let increment = options.increment.unwrap_or(1);
        let counts_down = increment < 0;
        let (default_min, default_max) = if counts_down {
            (type_min, -1)
        } else {
            (1, type_max)
        };
        let min_value = options.min_value.unwrap_or(default_min);
        let max_value = options.max_value.unwrap_or(default_max);
        let first = if counts_down { max_value } else { min_value };
        Self {
            increment,
            min_value,
            max_value,
            start_with: options.start_with.unwrap_or(first),
            cache: options.cache.unwrap_or(1),
            cycle: options.cycle,
        }
    }
}

pub(crate) fn sequence_entity(sequence: &Sequence) -> SequenceEntity {
    let counting = Counting::new(&sequence.options, i64::MIN, i64::MAX);
    SequenceEntity {
        schema: sequence.schema.unwrap_or(DEFAULT_SCHEMA).to_owned(),
        name: sequence.name.to_owned(),
        increment_by: counting.increment.to_string(),
        min_value: counting.min_value.to_string(),
        max_value: counting.max_value.to_string(),
        start_with: counting.start_with.to_string(),
        cache_size: counting.cache,
        cycle: counting.cycle,
    }
}

pub(crate) fn create_sequence(new: &SequenceEntity) -> String {
    let name = name_with_public(new);
    let cycle = if new.cycle { " CYCLE" } else { "" };
    format!("CREATE SEQUENCE {name} {}{cycle};", options_clause(new))
}

pub(crate) fn drop_sequence(old: &SequenceEntity) -> String {
    format!("DROP SEQUENCE {};", name_with_public(old))
}

/// Without `NO CYCLE` Postgres keeps the cycle, which Drizzle does not write.
pub(crate) fn alter_sequence(old: &SequenceEntity, new: &SequenceEntity) -> String {
    let name = name_in_schema(&new.schema, &new.name);
    let cycle = match (old.cycle, new.cycle) {
        (_, true) => " CYCLE",
        (true, false) => " NO CYCLE",
        (false, false) => "",
    };
    format!("ALTER SEQUENCE {name} {}{cycle};", options_clause(new))
}

pub(crate) fn rename_sequence(schema: &str, old_name: &str, new_name: &str) -> String {
    let old = name_in_schema(schema, old_name);
    format!("ALTER SEQUENCE {old} RENAME TO {};", quoted(new_name))
}

pub(crate) fn move_sequence(old: &SequenceEntity, new_schema: &str) -> String {
    let old = name_in_schema(&old.schema, &old.name);
    format!("ALTER SEQUENCE {old} SET SCHEMA {};", quoted(new_schema))
}

fn options_clause(sequence: &SequenceEntity) -> String {
    format!(
        "INCREMENT BY {} MINVALUE {} MAXVALUE {} START WITH {} CACHE {}",
        sequence.increment_by,
        sequence.min_value,
        sequence.max_value,
        sequence.start_with,
        sequence.cache_size,
    )
}

/// Drizzle writes `public` in front of a sequence that it creates or drops, but not of one
/// that it changes.
fn name_with_public(sequence: &SequenceEntity) -> String {
    format!("{}.{}", quoted(&sequence.schema), quoted(&sequence.name))
}
