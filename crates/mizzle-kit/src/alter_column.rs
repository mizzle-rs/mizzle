//! The SQL that changes the type, the default, `not null` and the identity of a column, as
//! drizzle-kit writes it (`alterColumnConvertor`,
//! `drizzle-kit/src/dialects/postgres/convertor.ts:353`).

use crate::create_sql::{default_with_cast, type_name};
use crate::default_name::serial_sequence;
use crate::entity::ColumnEntity;
use crate::identity::{
    changed_options, continue_after_rows, continue_after_serial, identity_clause,
};
use crate::quoting::{name_in_schema, quoted, text_literal};
use crate::sequence::rename_sequence;

/// The name of a serial's sequence while an identity takes its place. The statements of a
/// column stand together, so several columns can use it one after the other.
const REPLACED_SERIAL: &str = "mizzle_replaced_serial";

/// The statements that turn `old` into `new`. A column that is `in_primary_key` at this point is
/// `not null` already. A column that is not generated any more has no expression at this point.
pub(crate) fn alter_column(
    old: &ColumnEntity,
    new: &ColumnEntity,
    in_primary_key: bool,
) -> Vec<String> {
    let mut statements = Vec::new();
    // The default that the column has in the database at this point.
    let mut default = old.default.as_ref();

    // Postgres refuses a default beside an identity.
    if old.identity.is_some() && new.identity.is_none() {
        statements.push(alter(new, "DROP IDENTITY"));
    }
    if gets_new_type(old, new) {
        if default.is_some() && !postgres_converts_the_default(old, new) {
            statements.push(drop_default(new));
            default = None;
        }
        statements.extend(change_type(old, new));
    }
    if default != new.default.as_ref() {
        statements.push(match &new.default {
            Some(default) => set_default(new, default),
            None => drop_default(new),
        });
    }
    if old.not_null != new.not_null && !in_primary_key {
        let action = if new.not_null {
            "SET NOT NULL"
        } else {
            "DROP NOT NULL"
        };
        statements.push(alter(new, action));
    }
    // It comes last, because Postgres refuses it for a nullable column.
    statements.extend(set_identity(old, new));
    statements
}

/// The column keeps its values, which nothing computes any more.
pub(crate) fn drop_expression(column: &ColumnEntity) -> String {
    alter(column, "DROP EXPRESSION")
}

fn set_identity(old: &ColumnEntity, new: &ColumnEntity) -> Vec<String> {
    let mut statements = Vec::new();
    match (&old.identity, &new.identity) {
        (_, None) => {}
        (None, Some(identity)) => {
            let clause = identity_clause(new, identity);
            statements.push(alter(new, &format!("ADD {clause}")));
            if old.is_serial() {
                let serial = name_in_schema(&new.schema, REPLACED_SERIAL);
                statements.push(continue_after_serial(new, identity, &serial));
                statements.push(format!("DROP SEQUENCE {serial};"));
            } else {
                statements.push(continue_after_rows(new, identity));
            }
        }
        (Some(old_identity), Some(identity)) => {
            // Drizzle writes nothing for another name.
            if old_identity.name != identity.name {
                let rename = rename_sequence(&new.schema, &old_identity.name, &identity.name);
                statements.push(rename);
            }
            let actions = changed_options(old_identity, identity);
            if !actions.is_empty() {
                // In one statement, unlike in Drizzle: Postgres checks the start against the
                // minimum and the maximum after each one.
                statements.push(alter(new, &actions.join(" ")));
            }
        }
    }
    statements
}

pub(crate) fn gets_new_type(old: &ColumnEntity, new: &ColumnEntity) -> bool {
    old.sql_type != new.sql_type
        || old.type_schema != new.type_schema
        || old.dimensions != new.dimensions
}

/// Postgres has a cast from every type to a text. For another type it can refuse the old
/// default, although the `USING` below converts the rows. The default of an enum has a cast,
/// which would keep the enum in use.
fn postgres_converts_the_default(old: &ColumnEntity, new: &ColumnEntity) -> bool {
    let (name, _length) = new.sql_type.split_once('(').unwrap_or((&new.sql_type, ""));
    let is_text = ["text", "varchar", "char"].contains(&name);
    is_text && !old.is_enum() && !new.is_enum() && old.dimensions == new.dimensions
}

fn change_type(old: &ColumnEntity, new: &ColumnEntity) -> Vec<String> {
    let column = quoted(&new.name);
    let set_type = set_data_type(old, new);

    // A serial is an integer whose default takes the next number of a sequence.
    let table = name_in_schema(&new.schema, &new.table);
    let sequence_name = serial_sequence(&new.table, &new.name);
    let sequence = name_in_schema(&new.schema, &sequence_name);
    let sequence_text = text_literal(&sequence);
    match (old.is_serial(), new.is_serial()) {
        // The identity needs the name of the sequence, and then its last number.
        (true, false) if new.identity.is_some() => vec![
            drop_default(new),
            rename_sequence(&new.schema, &sequence_name, REPLACED_SERIAL),
            set_type,
        ],
        (true, false) => vec![
            drop_default(new),
            format!("DROP SEQUENCE {sequence};"),
            set_type,
        ],
        (false, true) => vec![
            format!("CREATE SEQUENCE {sequence};"),
            alter(new, &format!("SET DEFAULT nextval({sequence_text})")),
            format!("ALTER SEQUENCE {sequence} OWNED BY {table}.{column};"),
            set_type,
            // A sequence starts at 1, which a row can have already.
            format!(
                "SELECT setval({sequence_text}, \
                 (SELECT GREATEST(MAX({column}), 0) + 1 FROM {table}), false);"
            ),
        ],
        _ => vec![set_type],
    }
}

/// The statement that converts the values of the column.
pub(crate) fn set_data_type(old: &ColumnEntity, new: &ColumnEntity) -> String {
    // Postgres has no cast from one enum to another.
    if old.is_enum() && new.is_enum() {
        cast_to_type(new, "::text")
    } else {
        cast_to_type(new, "")
    }
}

/// `first_cast` is applied to the old value before the cast to the type of `column`.
fn cast_to_type(column: &ColumnEntity, first_cast: &str) -> String {
    let name = quoted(&column.name);
    let brackets = column.brackets();
    let sql_type = format!("{}{brackets}", type_without_serial(column));
    alter(
        column,
        &format!("SET DATA TYPE {sql_type} USING {name}{first_cast}::{sql_type}"),
    )
}

/// Frees the enum of `column`, so that Postgres can drop it.
pub(crate) fn enum_to_text(column: &ColumnEntity) -> Vec<String> {
    let brackets = column.brackets();
    let mut statements = vec![alter(column, &format!("SET DATA TYPE text{brackets}"))];
    if column.default.is_some() {
        statements.push(drop_default(column));
    }
    statements
}

pub(crate) fn drop_default(column: &ColumnEntity) -> String {
    alter(column, "DROP DEFAULT")
}

/// Gives `column` its enum and its default after [`enum_to_text`].
pub(crate) fn text_to_enum(column: &ColumnEntity) -> Vec<String> {
    let mut statements = vec![cast_to_type(column, "")];
    if let Some(default) = &column.default {
        statements.push(set_default(column, default));
    }
    statements
}

pub(crate) fn set_default(column: &ColumnEntity, default: &str) -> String {
    let default = default_with_cast(column, default);
    alter(column, &format!("SET DEFAULT {default}"))
}

/// `serial` is a type only when a column is created.
fn type_without_serial(column: &ColumnEntity) -> String {
    if !column.is_serial() {
        return type_name(column);
    }
    let integer = match column.sql_type.to_ascii_lowercase().as_str() {
        "smallserial" => "smallint",
        "bigserial" => "bigint",
        _ => "int",
    };
    integer.to_owned()
}

fn alter(column: &ColumnEntity, action: &str) -> String {
    let table = name_in_schema(&column.schema, &column.table);
    let name = quoted(&column.name);
    format!("ALTER TABLE {table} ALTER COLUMN {name} {action};")
}
