//! The SQL that creates each kind of entity, the same as drizzle-kit writes
//! (`drizzle-kit/src/dialects/postgres/convertor.ts`).

use crate::default_name::{self, MAX_NAME_LENGTH};
use crate::entity::{
    CheckEntity, ColumnEntity, EnumEntity, ForeignKeyEntity, IndexColumn, IndexEntity,
    PrimaryKeyEntity, SchemaEntity, TableEntity, UniqueConstraintEntity,
};
use crate::identity::identity_clause;
use crate::quoting::{name_in_schema, quoted, quoted_list, text_literal};

/// A new table with everything that `create table` can hold. Indexes and foreign
/// keys are statements of their own.
pub(crate) struct NewTable<'a> {
    pub(crate) table: &'a TableEntity,
    pub(crate) columns: Vec<&'a ColumnEntity>,
    pub(crate) primary_key: Option<&'a PrimaryKeyEntity>,
    pub(crate) unique_constraints: Vec<&'a UniqueConstraintEntity>,
    pub(crate) checks: Vec<&'a CheckEntity>,
}

pub(crate) fn create_schema(schema: &SchemaEntity) -> String {
    format!("CREATE SCHEMA {};\n", quoted(&schema.name))
}

pub(crate) fn create_enum(new: &EnumEntity) -> String {
    let labels: Vec<String> = new.values.iter().map(|label| text_literal(label)).collect();
    let name = name_in_schema(&new.schema, &new.name);
    format!("CREATE TYPE {name} AS ENUM({});", labels.join(", "))
}

pub(crate) fn create_table(new: &NewTable<'_>) -> String {
    let mut lines: Vec<String> = Vec::new();
    for column in &new.columns {
        lines.push(column_of_new_table(column, new));
    }
    if let Some(key) = new.primary_key
        && !is_written_on_its_column(key)
    {
        let name = quoted(&key.name);
        let columns = quoted_list(&key.columns);
        lines.push(format!("CONSTRAINT {name} PRIMARY KEY({columns})"));
    }
    for constraint in &new.unique_constraints {
        if constraint.columns.len() > 1 {
            lines.push(unique_constraint(constraint));
        }
    }
    for check in &new.checks {
        lines.push(check_constraint(check));
    }

    let name = name_in_schema(&new.table.schema, &new.table.name);
    let lines: Vec<String> = lines.iter().map(|line| format!("\t{line}")).collect();
    format!("CREATE TABLE {name} (\n{}\n);\n", lines.join(",\n"))
}

/// A line of `create table`. A key of only this column is a part of it.
fn column_of_new_table(column: &ColumnEntity, new: &NewTable<'_>) -> String {
    let mut line = name_and_type(column);
    if let Some(key) = new.primary_key
        && is_written_on_its_column(key)
        && key.columns.contains(&column.name)
    {
        line.push_str(" PRIMARY KEY");
    }
    line.push_str(&default_and_generated(column));
    line.push_str(not_null(column, new.primary_key));
    for constraint in &new.unique_constraints {
        if constraint.columns != [column.name.as_str()] {
            continue;
        }
        if constraint.name_explicit || constraint.name.len() > MAX_NAME_LENGTH {
            line.push_str(" CONSTRAINT ");
            line.push_str(&quoted(&constraint.name));
        }
        line.push_str(" UNIQUE");
        line.push_str(nulls_clause(constraint));
    }
    line.push_str(&identity(column));
    line
}

/// `primary_key` is that of the table after the migration. The statement creates it too when
/// `with_primary_key` is set.
pub(crate) fn add_column(
    column: &ColumnEntity,
    primary_key: Option<&PrimaryKeyEntity>,
    with_primary_key: bool,
) -> String {
    format!(
        "ALTER TABLE {} ADD COLUMN {}{}{}{}{};",
        name_in_schema(&column.schema, &column.table),
        name_and_type(column),
        if with_primary_key { " PRIMARY KEY" } else { "" },
        default_and_generated(column),
        not_null(column, primary_key),
        identity(column),
    )
}

pub(crate) fn add_primary_key(key: &PrimaryKeyEntity) -> String {
    let table = name_in_schema(&key.schema, &key.table);
    let columns = quoted_list(&key.columns);
    if !key.name_explicit && postgres_gives_the_name(key) {
        return format!("ALTER TABLE {table} ADD PRIMARY KEY ({columns});");
    }
    let name = quoted(&key.name);
    format!("ALTER TABLE {table} ADD CONSTRAINT {name} PRIMARY KEY({columns});")
}

pub(crate) fn add_unique_constraint(constraint: &UniqueConstraintEntity) -> String {
    format!(
        "ALTER TABLE {} ADD {};",
        name_in_schema(&constraint.schema, &constraint.table),
        unique_constraint(constraint),
    )
}

pub(crate) fn add_check(check: &CheckEntity) -> String {
    format!(
        "ALTER TABLE {} ADD {};",
        name_in_schema(&check.schema, &check.table),
        check_constraint(check),
    )
}

pub(crate) fn add_foreign_key(key: &ForeignKeyEntity) -> String {
    format!(
        "ALTER TABLE {} ADD {};",
        name_in_schema(&key.schema, &key.table),
        foreign_key_constraint(key),
    )
}

pub(crate) fn foreign_key_constraint(key: &ForeignKeyEntity) -> String {
    let mut sql = format!(
        "CONSTRAINT {} FOREIGN KEY ({}) REFERENCES {}({})",
        quoted(&key.name),
        quoted_list(&key.columns),
        name_in_schema(&key.schema_to, &key.table_to),
        quoted_list(&key.columns_to),
    );
    for (event, action) in [("DELETE", &key.on_delete), ("UPDATE", &key.on_update)] {
        // What Postgres does without the clause.
        if action != "NO ACTION" {
            sql.push_str(&format!(" ON {event} {action}"));
        }
    }
    sql
}

pub(crate) fn create_index(index: &IndexEntity) -> String {
    let keys: Vec<String> = index.columns.iter().map(index_key).collect();
    let mut sql = format!(
        "CREATE {}INDEX {} ON {}",
        if index.is_unique { "UNIQUE " } else { "" },
        quoted(&index.name),
        name_in_schema(&index.schema, &index.table),
    );
    if index.method != "btree" {
        sql.push_str(&format!(" USING {}", index.method));
    }
    sql.push_str(&format!(" ({})", keys.join(",")));
    if !index.storage_parameters.is_empty() {
        sql.push_str(&format!(" WITH ({})", index.storage_parameters));
    }
    if let Some(condition) = &index.condition {
        sql.push_str(&format!(" WHERE {condition}"));
    }
    sql.push(';');
    sql
}

/// The order is left out where it is Postgres's default.
fn index_key(key: &IndexColumn) -> String {
    let value = if key.is_expression {
        key.value.clone()
    } else {
        quoted(&key.value)
    };
    let order = match (key.asc, key.nulls_first) {
        (true, false) => "",
        (true, true) => " NULLS FIRST",
        (false, true) => " DESC",
        (false, false) => " DESC NULLS LAST",
    };
    format!("{value}{order}")
}

fn unique_constraint(constraint: &UniqueConstraintEntity) -> String {
    format!(
        "CONSTRAINT {} UNIQUE{}({})",
        quoted(&constraint.name),
        nulls_clause(constraint),
        quoted_list(&constraint.columns),
    )
}

fn nulls_clause(constraint: &UniqueConstraintEntity) -> &'static str {
    if constraint.nulls_not_distinct {
        " NULLS NOT DISTINCT"
    } else {
        ""
    }
}

pub(crate) fn check_constraint(check: &CheckEntity) -> String {
    format!("CONSTRAINT {} CHECK ({})", quoted(&check.name), check.value)
}

fn name_and_type(column: &ColumnEntity) -> String {
    let brackets = column.brackets();
    format!("{} {}{brackets}", quoted(&column.name), type_name(column))
}

/// The type of the column without the brackets of an array.
pub(crate) fn type_name(column: &ColumnEntity) -> String {
    match &column.type_schema {
        Some(schema) => name_in_schema(schema, &column.sql_type),
        None => column.sql_type.clone(),
    }
}

/// The end of the definition of an identity column, or an empty text.
fn identity(column: &ColumnEntity) -> String {
    match &column.identity {
        Some(identity) => format!(" {}", identity_clause(column, identity)),
        None => String::new(),
    }
}

fn default_and_generated(column: &ColumnEntity) -> String {
    let mut sql = String::new();
    if let Some(default) = &column.default {
        sql.push_str(" DEFAULT ");
        sql.push_str(&default_with_cast(column, default));
    }
    if let Some(generated) = &column.generated {
        let expression = &generated.expression;
        sql.push_str(&format!(" GENERATED ALWAYS AS ({expression}) STORED"));
    }
    sql
}

/// It is left out where Postgres adds it: for a serial, for an identity column, and for a
/// column of the primary key. Drizzle also leaves it out for a new generated column of a table
/// that exists, which can then be `NULL`.
fn not_null(column: &ColumnEntity, primary_key: Option<&PrimaryKeyEntity>) -> &'static str {
    let in_primary_key = primary_key.is_some_and(|key| key.columns.contains(&column.name));
    let is_numbered = column.is_serial() || column.identity.is_some();
    if column.not_null && !in_primary_key && !is_numbered {
        " NOT NULL"
    } else {
        ""
    }
}

/// `default` with the cast that the default of an enum or an array needs. As in Drizzle, an
/// array of any dimensions is cast to `type[]`, which Postgres reads as the same type.
pub(crate) fn default_with_cast(column: &ColumnEntity, default: &str) -> String {
    let needs_cast = column.is_enum() || column.dimensions > 0;
    let brackets = if column.dimensions > 0 { "[]" } else { "" };
    let cast = format!("::{}{brackets}", type_name(column));
    // The text of a `sql!` can have the cast already.
    if !needs_cast || default.ends_with(&cast) {
        default.to_owned()
    } else {
        format!("{default}{cast}")
    }
}

/// Whether `create table` writes the key as `"id" integer PRIMARY KEY`.
pub(crate) fn is_written_on_its_column(key: &PrimaryKeyEntity) -> bool {
    key.columns.len() == 1 && postgres_gives_the_name(key)
}

/// Whether the key gets its name from Postgres when the statement has none. Postgres shortens
/// a long name in its own way, and gives the new name of a renamed table, whose key can still
/// have the old one. Later migrations would not find the key then.
fn postgres_gives_the_name(key: &PrimaryKeyEntity) -> bool {
    key.name == default_name::primary_key(&key.table) && key.name.len() <= MAX_NAME_LENGTH
}
