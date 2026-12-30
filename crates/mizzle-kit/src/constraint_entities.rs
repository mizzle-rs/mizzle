//! The entities of the indexes and the constraints of one table.

use mizzle::{
    IndexedValue, ReferentialAction, SchemaCheck, SchemaForeignKey, SchemaIndex, SchemaIndexKey,
    SchemaTable, SchemaUniqueConstraint,
};

use crate::entity::{
    CheckEntity, ForeignKeyEntity, IndexColumn, IndexEntity, PrimaryKeyEntity,
    UniqueConstraintEntity,
};
use crate::schema_entities::{DEFAULT_SCHEMA, full_name, schema_name};
use crate::{SchemaMistake, default_name};

pub(crate) fn index_entity(
    table: &SchemaTable,
    index: &SchemaIndex,
) -> Result<IndexEntity, SchemaMistake> {
    let name = match &index.name {
        Some(name) => name.clone(),
        None => default_name::index(table.info.name, &column_names(table, index)?),
    };
    let storage_parameters: Vec<String> = index
        .storage_parameters
        .iter()
        .map(|(parameter, value)| format!("{parameter}={value}"))
        .collect();
    // `where true` is every row, as no condition is (`drizzle.ts:576`).
    let condition = index.condition.clone().filter(|sql| sql != "true");
    Ok(IndexEntity {
        schema: schema_name(table).to_owned(),
        table: table.info.name.to_owned(),
        name,
        name_explicit: index.name.is_some(),
        columns: index.keys.iter().map(index_column).collect(),
        is_unique: index.unique,
        condition,
        storage_parameters: storage_parameters.join(", "),
        method: index.method.to_owned(),
        concurrently: false,
    })
}

/// The columns of an index without a name, which its default name is made of.
fn column_names(
    table: &SchemaTable,
    index: &SchemaIndex,
) -> Result<Vec<&'static str>, SchemaMistake> {
    let column_name = |key: &SchemaIndexKey| match &key.value {
        IndexedValue::ColumnName(name) => Ok(*name),
        IndexedValue::Expression(expression) => Err(SchemaMistake::IndexWithoutName {
            table: full_name(table),
            expression: expression.clone(),
        }),
    };
    index.keys.iter().map(column_name).collect()
}

fn index_column(key: &SchemaIndexKey) -> IndexColumn {
    let (value, is_expression) = match &key.value {
        IndexedValue::ColumnName(name) => ((*name).to_owned(), false),
        IndexedValue::Expression(expression) => (expression.clone(), true),
    };
    IndexColumn {
        value,
        is_expression,
        asc: !key.descending,
        nulls_first: key.nulls_first,
        opclass: (),
    }
}

pub(crate) fn foreign_key_entities(table: &SchemaTable) -> Vec<ForeignKeyEntity> {
    let entity = |key: &SchemaForeignKey| ForeignKeyEntity {
        schema: schema_name(table).to_owned(),
        table: table.info.name.to_owned(),
        name: key.name.clone().unwrap_or_else(|| {
            default_name::foreign_key(table.info.name, &key.columns, key.table_to, &key.columns_to)
        }),
        name_explicit: key.name.is_some(),
        columns: owned(&key.columns),
        schema_to: key.schema_to.unwrap_or(DEFAULT_SCHEMA).to_owned(),
        table_to: key.table_to.to_owned(),
        columns_to: owned(&key.columns_to),
        on_update: action_sql(key.on_update).to_owned(),
        on_delete: action_sql(key.on_delete).to_owned(),
    };
    table.foreign_keys.iter().map(entity).collect()
}

fn action_sql(action: ReferentialAction) -> &'static str {
    match action {
        ReferentialAction::NoAction => "NO ACTION",
        ReferentialAction::Restrict => "RESTRICT",
        ReferentialAction::Cascade => "CASCADE",
        ReferentialAction::SetNull => "SET NULL",
        ReferentialAction::SetDefault => "SET DEFAULT",
    }
}

/// The primary key of `table`, or `None` when no column has the attribute.
pub(crate) fn primary_key_entity(table: &SchemaTable) -> Option<PrimaryKeyEntity> {
    let columns: Vec<String> = table
        .info
        .columns
        .iter()
        .filter(|column| column.primary_key)
        .map(|column| column.name.to_owned())
        .collect();
    if columns.is_empty() {
        return None;
    }
    Some(PrimaryKeyEntity {
        schema: schema_name(table).to_owned(),
        table: table.info.name.to_owned(),
        name: table
            .primary_key_name
            .clone()
            .unwrap_or_else(|| default_name::primary_key(table.info.name)),
        name_explicit: table.primary_key_name.is_some(),
        columns,
    })
}

pub(crate) fn unique_constraint_entities(table: &SchemaTable) -> Vec<UniqueConstraintEntity> {
    let entity = |constraint: &SchemaUniqueConstraint| UniqueConstraintEntity {
        schema: schema_name(table).to_owned(),
        table: table.info.name.to_owned(),
        name: constraint.name.clone().unwrap_or_else(|| {
            default_name::unique_constraint(table.info.name, &constraint.columns)
        }),
        name_explicit: constraint.name.is_some(),
        columns: owned(&constraint.columns),
        nulls_not_distinct: constraint.nulls_not_distinct,
    };
    table.unique_constraints.iter().map(entity).collect()
}

/// The name of each unique constraint with the columns of the primary key or of an earlier
/// unique constraint, and the name of that one.
///
/// `create table` keeps only the first, and when that has no name of its own, it gets the name
/// of the other one. Two constraints of one name are a mistake of their own.
pub(crate) fn redundant_unique_constraints(
    primary_key: Option<&PrimaryKeyEntity>,
    unique_constraints: &[UniqueConstraintEntity],
) -> Vec<(String, String)> {
    let mut redundant = Vec::new();
    for (position, constraint) in unique_constraints.iter().enumerate() {
        let same_key = primary_key.filter(|key| constraint.repeats_key(key));
        let same_constraint =
            (unique_constraints[..position].iter()).find(|earlier| constraint.repeats(earlier));
        let same_as = match (same_key, same_constraint) {
            (Some(key), _) => &key.name,
            (None, Some(earlier)) => &earlier.name,
            (None, None) => continue,
        };
        if *same_as != constraint.name {
            redundant.push((constraint.name.clone(), same_as.clone()));
        }
    }
    redundant
}

pub(crate) fn check_entities(table: &SchemaTable) -> Vec<CheckEntity> {
    let entity = |check: &SchemaCheck| CheckEntity {
        schema: schema_name(table).to_owned(),
        table: table.info.name.to_owned(),
        name: check.name.clone(),
        value: check.condition.clone(),
    };
    table.checks.iter().map(entity).collect()
}

fn owned(names: &[&str]) -> Vec<String> {
    names.iter().map(|&name| name.to_owned()).collect()
}
