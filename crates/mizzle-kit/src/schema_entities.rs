//! Reads a [`Schema`] into the entities of a snapshot, as `fromDrizzleSchema` and
//! `interimToDDL` do (`drizzle-kit/src/dialects/postgres/drizzle.ts:234`,
//! `ddl.ts:605`).

use mizzle::{ColumnInfo, PgEnum, Schema, SchemaTable, SchemaView, Sequence};

use crate::built_in_types::is_built_in_type;
use crate::constraint_entities::{
    check_entities, foreign_key_entities, index_entity, primary_key_entity,
    redundant_unique_constraints, unique_constraint_entities,
};
use crate::entity::{
    CheckEntity, ColumnEntity, Entity, EnumEntity, ForeignKeyEntity, GeneratedEntity,
    GeneratedType, IndexEntity, PrimaryKeyEntity, SchemaEntity, SequenceEntity, TableEntity,
    UniqueConstraintEntity, ViewEntity,
};
use crate::identity::identity_entity;
use crate::sequence::sequence_entity;
use crate::view_options::view_options_entity;
use crate::{SchemaError, SchemaMistake};

/// The schema of a table that names none.
pub(crate) const DEFAULT_SCHEMA: &str = "public";

/// The entities of `schema`, ordered by their kind as drizzle-kit orders them.
pub(crate) fn schema_entities(schema: &Schema) -> Result<Vec<Entity>, SchemaError> {
    let mut entities = EntitiesByKind::default();
    for table in schema.tables() {
        entities.add_table(table);
    }
    for sequence in schema.sequences() {
        entities.add_sequence(sequence);
    }
    for view in schema.views() {
        entities.add_view(view);
    }
    entities.refuse_repeated_index_names();
    entities.into_list()
}

/// The entities found so far, and the mistakes.
#[derive(Default)]
struct EntitiesByKind {
    schemas: Vec<SchemaEntity>,
    enums: Vec<EnumEntity>,
    tables: Vec<TableEntity>,
    columns: Vec<ColumnEntity>,
    indexes: Vec<IndexEntity>,
    foreign_keys: Vec<ForeignKeyEntity>,
    primary_keys: Vec<PrimaryKeyEntity>,
    unique_constraints: Vec<UniqueConstraintEntity>,
    checks: Vec<CheckEntity>,
    sequences: Vec<SequenceEntity>,
    views: Vec<ViewEntity>,
    mistakes: Vec<SchemaMistake>,
}

impl EntitiesByKind {
    fn add_table(&mut self, table: &SchemaTable) {
        let entity = table_entity(table);
        if self.tables.contains(&entity) {
            self.mistakes.push(SchemaMistake::DuplicateTable {
                table: full_name(table),
            });
            return;
        }
        self.add_schema(&entity.schema);
        self.tables.push(entity);
        self.add_columns(table);
        self.add_indexes(table);
        self.add_constraints(table);
    }

    fn add_schema(&mut self, name: &str) {
        let is_new = !self.schemas.iter().any(|schema| schema.name == name);
        if name != DEFAULT_SCHEMA && is_new {
            self.schemas.push(SchemaEntity {
                name: name.to_owned(),
            });
        }
    }

    /// An enum follows from the columns that use it, so most of them come here repeatedly.
    fn add_enum(&mut self, pg_enum: &PgEnum) {
        let entity = enum_entity(pg_enum);
        self.add_schema(&entity.schema);
        let is_same =
            |other: &&EnumEntity| other.schema == entity.schema && other.name == entity.name;
        match self.enums.iter().find(is_same) {
            None => {
                if entity.schema == DEFAULT_SCHEMA && is_built_in_type(&entity.name) {
                    self.mistakes.push(SchemaMistake::EnumNamedAsBuiltInType {
                        name: entity.name.clone(),
                    });
                }
                self.enums.push(entity);
            }
            Some(other) if other.values == entity.values => {}
            Some(other) => {
                let mistake = SchemaMistake::DifferentLabels {
                    name: format!("{}.{}", entity.schema, entity.name),
                    labels: other.values.clone(),
                    other_labels: entity.values,
                };
                if !self.mistakes.contains(&mistake) {
                    self.mistakes.push(mistake);
                }
            }
        }
    }

    fn add_columns(&mut self, table: &SchemaTable) {
        for column in repeated(table.info.columns.iter().map(|column| column.name)) {
            self.mistakes.push(SchemaMistake::DuplicateColumn {
                table: full_name(table),
                column: column.to_owned(),
            });
        }
        for column in table.info.columns {
            if let Some(pg_enum) = column.sql_type.and_then(|sql_type| sql_type.pg_enum) {
                self.add_enum(&pg_enum);
            }
            match column_entity(table, column) {
                Ok(entity) => self.columns.push(entity),
                Err(mistake) => self.mistakes.push(mistake),
            }
        }
    }

    fn add_indexes(&mut self, table: &SchemaTable) {
        for index in &table.indexes {
            match index_entity(table, index) {
                Ok(entity) => self.indexes.push(entity),
                Err(mistake) => self.mistakes.push(mistake),
            }
        }
    }

    fn add_constraints(&mut self, table: &SchemaTable) {
        let foreign_keys = foreign_key_entities(table);
        let primary_key = primary_key_entity(table);
        let unique_constraints = unique_constraint_entities(table);
        let checks = check_entities(table);

        if primary_key.is_none() && table.primary_key_name.is_some() {
            self.mistakes.push(SchemaMistake::NoPrimaryKeyToName {
                table: full_name(table),
            });
        }
        let names = (foreign_keys.iter().map(|entity| &entity.name))
            .chain(primary_key.iter().map(|entity| &entity.name))
            .chain(unique_constraints.iter().map(|entity| &entity.name))
            .chain(checks.iter().map(|entity| &entity.name));
        for name in repeated(names) {
            self.mistakes.push(SchemaMistake::DuplicateConstraint {
                table: full_name(table),
                name: name.clone(),
            });
        }
        let redundant = redundant_unique_constraints(primary_key.as_ref(), &unique_constraints);
        for (name, same_as) in redundant {
            self.mistakes
                .push(SchemaMistake::RedundantUniqueConstraint {
                    table: full_name(table),
                    name,
                    same_as,
                });
        }

        self.foreign_keys.extend(foreign_keys);
        self.primary_keys.extend(primary_key);
        self.unique_constraints.extend(unique_constraints);
        self.checks.extend(checks);
    }

    fn add_sequence(&mut self, sequence: &Sequence) {
        let entity = sequence_entity(sequence);
        let is_same =
            |other: &SequenceEntity| other.schema == entity.schema && other.name == entity.name;
        if self.sequences.iter().any(is_same) {
            self.mistakes.push(SchemaMistake::DuplicateSequence {
                sequence: format!("{}.{}", entity.schema, entity.name),
            });
            return;
        }
        self.add_schema(&entity.schema);
        self.sequences.push(entity);
    }

    /// Runs after the last table, because a view cannot have the name of one.
    fn add_view(&mut self, view: &SchemaView) {
        let entity = view_entity(view);
        let full_name = format!("{}.{}", entity.schema, entity.name);
        let mut tables = self.tables.iter().map(|table| (&table.schema, &table.name));
        let mut views = self.views.iter().map(|view| (&view.schema, &view.name));
        let name = (&entity.schema, &entity.name);
        if tables.any(|table| table == name) || views.any(|other| other == name) {
            let mistake = SchemaMistake::DuplicateView { view: full_name };
            self.mistakes.push(mistake);
            return;
        }
        if let Some(query_columns) = &view.query_columns
            && *query_columns != view.columns
        {
            let owned = |names: &[&str]| names.iter().map(|&name| name.to_owned()).collect();
            self.mistakes.push(SchemaMistake::OtherColumnsInView {
                view: full_name,
                columns: owned(&view.columns),
                query_columns: owned(query_columns),
            });
        }
        self.add_schema(&entity.schema);
        self.views.push(entity);
    }

    /// Runs after the last table, because the indexes of all tables of a Postgres
    /// schema share one set of names.
    fn refuse_repeated_index_names(&mut self) {
        let names = self
            .indexes
            .iter()
            .map(|index| (&index.schema, &index.name));
        for (schema, name) in repeated(names) {
            self.mistakes.push(SchemaMistake::DuplicateIndex {
                schema: schema.clone(),
                name: name.clone(),
            });
        }
    }

    fn into_list(self) -> Result<Vec<Entity>, SchemaError> {
        if !self.mistakes.is_empty() {
            return Err(SchemaError::new(self.mistakes));
        }
        let mut list: Vec<Entity> = Vec::new();
        list.extend(self.schemas.into_iter().map(Entity::Schema));
        list.extend(self.enums.into_iter().map(Entity::Enum));
        list.extend(self.tables.into_iter().map(Entity::Table));
        list.extend(self.columns.into_iter().map(Entity::Column));
        list.extend(self.indexes.into_iter().map(Entity::Index));
        list.extend(self.foreign_keys.into_iter().map(Entity::ForeignKey));
        list.extend(self.primary_keys.into_iter().map(Entity::PrimaryKey));
        list.extend(
            self.unique_constraints
                .into_iter()
                .map(Entity::UniqueConstraint),
        );
        list.extend(self.checks.into_iter().map(Entity::Check));
        list.extend(self.sequences.into_iter().map(Entity::Sequence));
        list.extend(self.views.into_iter().map(Entity::View));
        Ok(list)
    }
}

/// Each item that an earlier one equals.
fn repeated<T: PartialEq + Copy>(items: impl Iterator<Item = T>) -> Vec<T> {
    let mut seen: Vec<T> = Vec::new();
    let mut repeated = Vec::new();
    for item in items {
        if seen.contains(&item) {
            repeated.push(item);
        } else {
            seen.push(item);
        }
    }
    repeated
}

pub(crate) fn schema_name(table: &SchemaTable) -> &'static str {
    table.info.schema.unwrap_or(DEFAULT_SCHEMA)
}

/// The table with its schema, for an error.
pub(crate) fn full_name(table: &SchemaTable) -> String {
    format!("{}.{}", schema_name(table), table.info.name)
}

fn enum_entity(pg_enum: &PgEnum) -> EnumEntity {
    EnumEntity {
        schema: pg_enum.schema.unwrap_or(DEFAULT_SCHEMA).to_owned(),
        name: pg_enum.name.to_owned(),
        values: pg_enum
            .labels
            .iter()
            .map(|&label| label.to_owned())
            .collect(),
    }
}

fn view_entity(view: &SchemaView) -> ViewEntity {
    ViewEntity {
        schema: view.schema.unwrap_or(DEFAULT_SCHEMA).to_owned(),
        name: view.name.to_owned(),
        definition: view.definition.clone(),
        with: view_options_entity(view),
        with_no_data: view.with_no_data.then_some(true),
        using: view.using.map(str::to_owned),
        tablespace: view.tablespace.map(str::to_owned),
        materialized: view.materialized,
    }
}

fn table_entity(table: &SchemaTable) -> TableEntity {
    TableEntity {
        schema: schema_name(table).to_owned(),
        name: table.info.name.to_owned(),
        is_rls_enabled: false,
    }
}

fn column_entity(table: &SchemaTable, column: &ColumnInfo) -> Result<ColumnEntity, SchemaMistake> {
    let Some(sql_type) = column.sql_type else {
        return Err(SchemaMistake::MissingSqlType {
            table: full_name(table),
            column: column.name.to_owned(),
        });
    };
    let (name, type_schema) = match sql_type.pg_enum.as_ref().map(enum_entity) {
        Some(pg_enum) => (pg_enum.name, Some(pg_enum.schema)),
        None => (without_optional_spaces(sql_type.name), None),
    };
    let mut entity = ColumnEntity {
        schema: schema_name(table).to_owned(),
        table: table.info.name.to_owned(),
        name: column.name.to_owned(),
        sql_type: name,
        type_schema,
        not_null: column.not_null,
        dimensions: sql_type.dimensions,
        default: column.default_sql(),
        generated: column.generated_sql().map(|expression| GeneratedEntity {
            expression,
            generated_type: GeneratedType::Stored,
        }),
        identity: None,
    };
    if let Some(identity) = &column.identity {
        let sql_type = entity.full_type();
        entity.identity = identity_entity(table.info.name, column.name, &sql_type, identity);
        if entity.identity.is_none() {
            return Err(SchemaMistake::IdentityOfOtherType {
                table: full_name(table),
                column: column.name.to_owned(),
                sql_type,
            });
        }
    }
    Ok(entity)
}

/// `numeric(6, 2)` as `numeric(6,2)`, and `timestamp (3)` as `timestamp(3)`, so
/// that another spelling of a type is not a change of it (`drizzle.ts:127`).
fn without_optional_spaces(sql_type: &str) -> String {
    sql_type.replace(", ", ",").replace(" (", "(")
}
