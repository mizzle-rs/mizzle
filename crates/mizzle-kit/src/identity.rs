//! Identity columns: the entry of one in a snapshot, and the SQL that creates and changes
//! it. The same as drizzle-kit (`drizzle-kit/src/dialects/postgres/drizzle.ts:366`,
//! `convertor.ts:449`), except where a comment says so.

use mizzle::{Identity, IdentityKind};

use crate::default_name;
use crate::entity::{ColumnEntity, IdentityEntity, IdentityType};
use crate::quoting::{name_in_schema, quoted, text_literal};
use crate::sequence::Counting;

/// The entry for the identity column `table.column`, with the defaults of Postgres for what
/// `identity` leaves out. `None` when `sql_type` is not an integer type.
pub(crate) fn identity_entity(
    table: &str,
    column: &str,
    sql_type: &str,
    identity: &Identity,
) -> Option<IdentityEntity> {
    // Drizzle has the minimum of a `smallint` for every type.
    let (type_min, type_max) = integer_range(sql_type)?;
    let counting = Counting::new(&identity.options, type_min, type_max);
    let name = match identity.sequence_name {
        Some(name) => name.to_owned(),
        None => default_name::identity_sequence(table, column),
    };
    Some(IdentityEntity {
        name,
        identity_type: match identity.kind {
            IdentityKind::Always => IdentityType::Always,
            IdentityKind::ByDefault => IdentityType::ByDefault,
        },
        increment: counting.increment.to_string(),
        min_value: counting.min_value.to_string(),
        max_value: counting.max_value.to_string(),
        start_with: counting.start_with.to_string(),
        cache: counting.cache,
        cycle: counting.cycle,
    })
}

/// The smallest and the largest number of an integer type.
fn integer_range(sql_type: &str) -> Option<(i64, i64)> {
    match sql_type.to_ascii_lowercase().as_str() {
        "smallint" | "int2" => Some((i16::MIN.into(), i16::MAX.into())),
        "integer" | "int" | "int4" => Some((i32::MIN.into(), i32::MAX.into())),
        "bigint" | "int8" => Some((i64::MIN, i64::MAX)),
        _ => None,
    }
}

/// What follows the type in `create table` and `add column`, and `ADD` in `alter column`.
pub(crate) fn identity_clause(column: &ColumnEntity, identity: &IdentityEntity) -> String {
    format!(
        "GENERATED {} AS IDENTITY (sequence name {} INCREMENT BY {} MINVALUE {} MAXVALUE {} \
         START WITH {} CACHE {}{})",
        type_clause(identity),
        name_in_schema(&column.schema, &identity.name),
        identity.increment,
        identity.min_value,
        identity.max_value,
        identity.start_with,
        identity.cache,
        if identity.cycle { " CYCLE" } else { "" },
    )
}

fn type_clause(identity: &IdentityEntity) -> &'static str {
    match identity.identity_type {
        IdentityType::Always => "ALWAYS",
        IdentityType::ByDefault => "BY DEFAULT",
    }
}

/// Moves the new sequence of a column behind the numbers that its rows have. Drizzle does
/// it only for a serial, and gives the highest number to the next row again.
pub(crate) fn continue_after_rows(column: &ColumnEntity, identity: &IdentityEntity) -> String {
    let name = quoted(&column.name);
    let start = &identity.start_with;
    // Without rows `MAX` is `NULL`, which `GREATEST` ignores.
    let next = if counts_down(identity) {
        format!("LEAST(MIN({name}) - 1, {start})")
    } else {
        format!("GREATEST(MAX({name}) + 1, {start})")
    };
    set_next_number(column, identity, &next)
}

/// [`continue_after_rows`] for a column that was a serial with the sequence `serial`. Its
/// highest numbers can belong to deleted rows, which only the sequence knows. Drizzle drops
/// the sequence first and gives those numbers again.
pub(crate) fn continue_after_serial(
    column: &ColumnEntity,
    identity: &IdentityEntity,
    serial: &str,
) -> String {
    if counts_down(identity) {
        return continue_after_rows(column, identity);
    }
    let name = quoted(&column.name);
    let start = &identity.start_with;
    // `nextval` would fail for a sequence that reached its maximum.
    let next_of_serial = format!("(SELECT last_value + is_called::int FROM {serial})");
    let next = format!("GREATEST(MAX({name}) + 1, {next_of_serial}, {start})");
    set_next_number(column, identity, &next)
}

fn counts_down(identity: &IdentityEntity) -> bool {
    identity.increment.starts_with('-')
}

/// `next` is an expression over the rows of the column's table.
fn set_next_number(column: &ColumnEntity, identity: &IdentityEntity, next: &str) -> String {
    let sequence = text_literal(&name_in_schema(&column.schema, &identity.name));
    let table = name_in_schema(&column.schema, &column.table);
    format!("SELECT setval({sequence}, (SELECT {next} FROM {table}), false);")
}

/// What `alter column` has to do for `old` to become `new`, one action for each option.
pub(crate) fn changed_options(old: &IdentityEntity, new: &IdentityEntity) -> Vec<String> {
    let mut actions = Vec::new();
    if old.identity_type != new.identity_type {
        actions.push(format!("SET GENERATED {}", type_clause(new)));
    }
    if old.min_value != new.min_value {
        actions.push(format!("SET MINVALUE {}", new.min_value));
    }
    if old.max_value != new.max_value {
        actions.push(format!("SET MAXVALUE {}", new.max_value));
    }
    if old.increment != new.increment {
        actions.push(format!("SET INCREMENT BY {}", new.increment));
    }
    if old.start_with != new.start_with {
        actions.push(format!("SET START WITH {}", new.start_with));
    }
    if old.cache != new.cache {
        actions.push(format!("SET CACHE {}", new.cache));
    }
    if old.cycle != new.cycle {
        let cycle = if new.cycle { "CYCLE" } else { "NO CYCLE" };
        actions.push(format!("SET {cycle}"));
    }
    actions
}
