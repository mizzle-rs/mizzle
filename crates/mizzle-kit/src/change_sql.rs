//! The SQL that renames, drops or replaces each kind of entity, the same as drizzle-kit writes
//! (`drizzle-kit/src/dialects/postgres/convertor.ts`).

use crate::create_sql::{check_constraint, foreign_key_constraint};
use crate::entity::{
    CheckEntity, ColumnEntity, EnumEntity, ForeignKeyEntity, IndexEntity, SchemaEntity, TableEntity,
};
use crate::quoting::{name_in_schema, quoted, text_literal};
use crate::renamed_label::RenamedLabel;

pub(crate) fn rename_schema(old: &SchemaEntity, new: &SchemaEntity) -> String {
    let (old, new) = (quoted(&old.name), quoted(&new.name));
    format!("ALTER SCHEMA {old} RENAME TO {new};\n")
}

pub(crate) fn rename_enum(schema: &str, old_name: &str, new_name: &str) -> String {
    let old = name_in_schema(schema, old_name);
    format!("ALTER TYPE {old} RENAME TO {};", quoted(new_name))
}

pub(crate) fn move_enum(old: &EnumEntity, new_schema: &str) -> String {
    let old = name_in_schema(&old.schema, &old.name);
    format!("ALTER TYPE {old} SET SCHEMA {};", quoted(new_schema))
}

pub(crate) fn rename_label(label: &RenamedLabel) -> String {
    let name = name_in_schema(&label.enum_schema, &label.enum_name);
    let (old, new) = (text_literal(&label.old), text_literal(&label.new));
    format!("ALTER TYPE {name} RENAME VALUE {old} TO {new};")
}

pub(crate) fn rename_table(old: &TableEntity, new_name: &str) -> String {
    let table = name_in_schema(&old.schema, &old.name);
    format!("ALTER TABLE {table} RENAME TO {};", quoted(new_name))
}

/// `new` is still in `old_schema`, but has its new name already.
pub(crate) fn move_table(old_schema: &str, new: &TableEntity) -> String {
    let table = name_in_schema(old_schema, &new.name);
    format!("ALTER TABLE {table} SET SCHEMA {};\n", quoted(&new.schema))
}

pub(crate) fn rename_column(old: &ColumnEntity, new: &ColumnEntity) -> String {
    let table = name_in_schema(&old.schema, &old.table);
    let (old, new) = (quoted(&old.name), quoted(&new.name));
    format!("ALTER TABLE {table} RENAME COLUMN {old} TO {new};")
}

/// Renames a primary key, a foreign key, a unique constraint or a check.
pub(crate) fn rename_constraint(
    schema: &str,
    table: &str,
    old_name: &str,
    new_name: &str,
) -> String {
    let table = name_in_schema(schema, table);
    let (old, new) = (quoted(old_name), quoted(new_name));
    format!("ALTER TABLE {table} RENAME CONSTRAINT {old} TO {new};")
}

pub(crate) fn rename_index(old: &IndexEntity, new_name: &str) -> String {
    let old = name_in_schema(&old.schema, &old.name);
    format!("ALTER INDEX {old} RENAME TO {};", quoted(new_name))
}

/// Without `cascade`, so Postgres refuses to drop a schema that still has something.
pub(crate) fn drop_schema(schema: &SchemaEntity) -> String {
    format!("DROP SCHEMA {};\n", quoted(&schema.name))
}

pub(crate) fn drop_enum(old: &EnumEntity) -> String {
    format!("DROP TYPE {};", name_in_schema(&old.schema, &old.name))
}

pub(crate) fn drop_table(table: &TableEntity) -> String {
    format!("DROP TABLE {};", name_in_schema(&table.schema, &table.name))
}

pub(crate) fn drop_column(column: &ColumnEntity) -> String {
    let table = name_in_schema(&column.schema, &column.table);
    format!("ALTER TABLE {table} DROP COLUMN {};", quoted(&column.name))
}

/// Drops a primary key, a foreign key, a unique constraint or a check.
pub(crate) fn drop_constraint(schema: &str, table: &str, name: &str) -> String {
    let table = name_in_schema(schema, table);
    format!("ALTER TABLE {table} DROP CONSTRAINT {};", quoted(name))
}

pub(crate) fn drop_index(index: &IndexEntity) -> String {
    format!("DROP INDEX {};", name_in_schema(&index.schema, &index.name))
}

/// `key` replaces the foreign key of the same name.
pub(crate) fn replace_foreign_key(key: &ForeignKeyEntity) -> String {
    format!(
        "ALTER TABLE {} DROP CONSTRAINT {}, ADD {};",
        name_in_schema(&key.schema, &key.table),
        quoted(&key.name),
        foreign_key_constraint(key),
    )
}

/// `check` replaces the check of the same name.
pub(crate) fn replace_check(check: &CheckEntity) -> String {
    format!(
        "ALTER TABLE {} DROP CONSTRAINT {}, ADD {};",
        name_in_schema(&check.schema, &check.table),
        quoted(&check.name),
        check_constraint(check),
    )
}
