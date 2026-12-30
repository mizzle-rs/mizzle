//! The names of indexes, constraints and the sequences of identity columns that the schema
//! does not name, the same as drizzle-kit gives them
//! (`drizzle-kit/src/dialects/postgres/grammar.ts:1797`, `:2028` and `:2032`).

use crate::differences::find_same;
use crate::entity::Entity;

/// Postgres cuts off a longer name.
pub(crate) const MAX_NAME_LENGTH: usize = 63;

pub(crate) fn index(table: &str, columns: &[&str]) -> String {
    format!("{table}_{}_index", columns.join("_"))
}

pub(crate) fn primary_key(table: &str) -> String {
    format!("{table}_pkey")
}

/// Drizzle has two names: that of `.unique()` on a column, which is also the one
/// that Postgres gives, and that of `unique().on(..)` on a table
/// (`drizzle-orm/src/pg-core/unique-constraint.ts:10`).
pub(crate) fn unique_constraint(table: &str, columns: &[&str]) -> String {
    match columns {
        [column] => format!("{table}_{column}_key"),
        _ => format!("{table}_{}_unique", columns.join("_")),
    }
}

/// The sequence of an identity column.
pub(crate) fn identity_sequence(table: &str, column: &str) -> String {
    format!("{table}_{column}_seq")
}

/// The sequence of a serial. Postgres names it, and takes bytes from the longer one of the two
/// names until the whole fits.
pub(crate) fn serial_sequence(table: &str, column: &str) -> String {
    let available = MAX_NAME_LENGTH - "__seq".len();
    let (mut table_length, mut column_length) = (table.len(), column.len());
    while table_length + column_length > available {
        if table_length > column_length {
            table_length -= 1;
        } else {
            column_length -= 1;
        }
    }
    let table = &table[..table.floor_char_boundary(table_length)];
    let column = &column[..column.floor_char_boundary(column_length)];
    format!("{table}_{column}_seq")
}

/// `name` as Postgres stores it.
pub(crate) fn cut(name: &str) -> &str {
    &name[..name.floor_char_boundary(MAX_NAME_LENGTH)]
}

/// A name that is too long becomes a hash, with the table in front if it fits.
pub(crate) fn foreign_key(
    table: &str,
    columns: &[&str],
    table_to: &str,
    columns_to: &[&str],
) -> String {
    let columns = columns.join("_");
    let columns_to = columns_to.join("_");
    let name = format!("{table}_{columns}_{table_to}_{columns_to}_fkey");
    if name.len() <= MAX_NAME_LENGTH {
        return name;
    }
    let short_name = format!("{}_fkey", hash(&name));
    let with_table = format!("{table}_{short_name}");
    // Drizzle leaves the table out at 63 already, which would still fit.
    if with_table.len() < MAX_NAME_LENGTH {
        with_table
    } else {
        short_name
    }
}

/// Gives an index or a constraint of `current` the name that it has in `previous`, when
/// only its default name differs. The default name is made of the names of the table and
/// the columns, but Postgres does not change it when one of these is renamed. The same as
/// `preserveEntityNames` (`drizzle-kit/src/dialects/utils.ts:116`).
pub(crate) fn keep_default_names(previous: &[Entity], current: &mut [Entity]) {
    keep_sequence_names(previous, current);
    for old in previous {
        let Some(old_name) = old.clone().default_name_mut().cloned() else {
            continue;
        };
        if current.iter().any(|new| takes_the_name(new, old)) {
            continue;
        }
        for new in current.iter_mut() {
            let mut renamed = new.clone();
            if let Some(name) = renamed.default_name_mut() {
                name.clone_from(&old_name);
            }
            if renamed == *old {
                *new = renamed;
            }
        }
    }
}

/// Gives the sequence of an identity column in `current` the name that it has in `previous`,
/// unless the schema names it.
fn keep_sequence_names(previous: &[Entity], current: &mut [Entity]) {
    for new in current {
        let Some(old) = find_same(previous, new) else {
            continue;
        };
        if let (Entity::Column(old), Entity::Column(new)) = (old, new)
            && let (Some(old_identity), Some(new_identity)) = (&old.identity, &mut new.identity)
            && new_identity.name == identity_sequence(&new.table, &new.name)
        {
            new_identity.name.clone_from(&old_identity.name);
        }
    }
}

/// Whether `old` cannot have its name beside `new`. The indexes of all tables of a
/// Postgres schema share one set of names.
fn takes_the_name(new: &Entity, old: &Entity) -> bool {
    match (new, old) {
        (Entity::Index(new), Entity::Index(old)) => {
            new.schema == old.schema && new.name == old.name
        }
        _ => new.is_same(old),
    }
}

/// Twelve letters and digits that depend on the whole text, as `hash` of
/// drizzle-kit gives them (`drizzle-kit/src/dialects/common.ts:14`).
fn hash(text: &str) -> String {
    const DIGITS: &[u8; 62] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    const BASE: u128 = 62;
    const LENGTH: u32 = 12;
    const COMBINATIONS: u128 = BASE.pow(LENGTH);

    let mut hash: u128 = 0;
    let mut power: u128 = 1;
    for character in text.chars() {
        hash = (hash + u128::from(u32::from(character)) * power) % COMBINATIONS;
        power = (power * 53) % COMBINATIONS;
    }

    let mut digits = Vec::new();
    for _ in 0..LENGTH {
        // The remainder is below 62, so the index exists.
        digits.push(char::from(DIGITS[(hash % BASE) as usize]));
        hash /= BASE;
    }
    digits.iter().rev().collect()
}
