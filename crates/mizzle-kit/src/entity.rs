//! [`Entity`]: one entry of `ddl` in a snapshot. The names and the fields are
//! those of drizzle-kit (`drizzle-kit/src/dialects/postgres/ddl.ts:19`).

use core::fmt;

use serde::{Deserialize, Serialize};

use crate::default_name;
use crate::view_options::ViewOptionsEntity;

/// Something that a migration creates. `entityType` in the file says which.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "entityType")]
pub(crate) enum Entity {
    #[serde(rename = "schemas")]
    Schema(SchemaEntity),
    #[serde(rename = "enums")]
    Enum(EnumEntity),
    #[serde(rename = "tables")]
    Table(TableEntity),
    #[serde(rename = "columns")]
    Column(ColumnEntity),
    #[serde(rename = "indexes")]
    Index(IndexEntity),
    #[serde(rename = "fks")]
    ForeignKey(ForeignKeyEntity),
    #[serde(rename = "pks")]
    PrimaryKey(PrimaryKeyEntity),
    #[serde(rename = "uniques")]
    UniqueConstraint(UniqueConstraintEntity),
    #[serde(rename = "checks")]
    Check(CheckEntity),
    #[serde(rename = "sequences")]
    Sequence(SequenceEntity),
    #[serde(rename = "views")]
    View(ViewEntity),
}

/// Where an entity is, which tells it apart from the others of its kind.
#[derive(PartialEq)]
struct Path<'a> {
    kind: &'static str,
    schema: Option<&'a str>,
    table: Option<&'a str>,
    name: &'a str,
}

impl Entity {
    fn path(&self) -> Path<'_> {
        let (kind, schema, table, name) = match self {
            Self::Schema(it) => ("schema", None, None, &it.name),
            Self::Enum(it) => ("enum", Some(&it.schema), None, &it.name),
            Self::Table(it) => ("table", Some(&it.schema), None, &it.name),
            Self::Column(it) => ("column", Some(&it.schema), Some(&it.table), &it.name),
            Self::Index(it) => ("index", Some(&it.schema), Some(&it.table), &it.name),
            Self::ForeignKey(it) => ("foreign key", Some(&it.schema), Some(&it.table), &it.name),
            Self::PrimaryKey(it) => ("primary key", Some(&it.schema), Some(&it.table), &it.name),
            Self::UniqueConstraint(it) => (
                "unique constraint",
                Some(&it.schema),
                Some(&it.table),
                &it.name,
            ),
            Self::Check(it) => ("check", Some(&it.schema), Some(&it.table), &it.name),
            Self::Sequence(it) => ("sequence", Some(&it.schema), None, &it.name),
            Self::View(it) => ("view", Some(&it.schema), None, &it.name),
        };
        Path {
            kind,
            schema: schema.map(String::as_str),
            table: table.map(String::as_str),
            name,
        }
    }

    /// What it is, in the words of an error message.
    pub(crate) fn kind(&self) -> &'static str {
        self.path().kind
    }

    pub(crate) fn name(&self) -> &str {
        self.path().name
    }

    /// The Postgres schema that it is in. A schema is in none.
    pub(crate) fn schema(&self) -> Option<&str> {
        self.path().schema
    }

    /// The Postgres schema that it is in, and its name, as [`path`](Self::path) has them.
    pub(crate) fn schema_and_name_mut(&mut self) -> (Option<&mut String>, &mut String) {
        match self {
            Self::Schema(it) => (None, &mut it.name),
            Self::Enum(it) => (Some(&mut it.schema), &mut it.name),
            Self::Table(it) => (Some(&mut it.schema), &mut it.name),
            Self::Column(it) => (Some(&mut it.schema), &mut it.name),
            Self::Index(it) => (Some(&mut it.schema), &mut it.name),
            Self::ForeignKey(it) => (Some(&mut it.schema), &mut it.name),
            Self::PrimaryKey(it) => (Some(&mut it.schema), &mut it.name),
            Self::UniqueConstraint(it) => (Some(&mut it.schema), &mut it.name),
            Self::Check(it) => (Some(&mut it.schema), &mut it.name),
            Self::Sequence(it) => (Some(&mut it.schema), &mut it.name),
            Self::View(it) => (Some(&mut it.schema), &mut it.name),
        }
    }

    /// The name with the schema and the table in front, such as `public.users.id`.
    pub(crate) fn full_name(&self) -> String {
        let path = self.path();
        let parts = [path.schema, path.table, Some(path.name)];
        let parts: Vec<&str> = parts.into_iter().flatten().collect();
        parts.join(".")
    }

    /// The name of an index or a constraint that the schema does not name.
    pub(crate) fn default_name_mut(&mut self) -> Option<&mut String> {
        match self {
            Self::Index(it) if !it.name_explicit => Some(&mut it.name),
            Self::ForeignKey(it) if !it.name_explicit => Some(&mut it.name),
            Self::PrimaryKey(it) if !it.name_explicit => Some(&mut it.name),
            Self::UniqueConstraint(it) if !it.name_explicit => Some(&mut it.name),
            _ => None,
        }
    }

    /// Whether both are the same thing, in two states of the schema.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        self.path() == other.path()
    }

    /// Whether both have one name in a set of names that Postgres keeps for a schema. One set
    /// is for the relations, the other one for the types.
    pub(crate) fn shares_name_with(&self, other: &Self) -> bool {
        let is_equal = |name: Option<&str>, other: Option<&str>| {
            name.is_some() && name.map(default_name::cut) == other.map(default_name::cut)
        };
        self.path().schema == other.path().schema
            && (is_equal(self.relation_name(), other.relation_name())
                || is_equal(self.type_name(), other.type_name()))
    }

    /// The name of a table, a view, an index or a sequence. A primary key and a unique constraint
    /// have an index, and an identity column has a sequence.
    fn relation_name(&self) -> Option<&str> {
        match self {
            Self::Table(_)
            | Self::Index(_)
            | Self::PrimaryKey(_)
            | Self::UniqueConstraint(_)
            | Self::Sequence(_)
            | Self::View(_) => Some(self.name()),
            Self::Column(column) => Some(&column.identity.as_ref()?.name),
            Self::Schema(_) | Self::Enum(_) | Self::ForeignKey(_) | Self::Check(_) => None,
        }
    }

    /// The name of a type. A table and a view have the type of their rows. A sequence has none, but
    /// Postgres refuses to create one with the name of a type.
    fn type_name(&self) -> Option<&str> {
        match self {
            Self::Enum(_) | Self::Table(_) | Self::View(_) => Some(self.name()),
            Self::Sequence(_) | Self::Column(_) => self.relation_name(),
            _ => None,
        }
    }

    /// The schema and the table of a column, an index or a constraint.
    pub(crate) fn table(&self) -> Option<(&str, &str)> {
        let path = self.path();
        Some((path.schema?, path.table?))
    }

    /// Whether this is a column, an index or a constraint of the table.
    pub(crate) fn belongs_to(&self, schema: &str, table: &str) -> bool {
        self.table() == Some((schema, table))
    }

    /// Whether this is a table, an enum, a sequence or a view of the Postgres schema. What
    /// belongs to a table is not meant.
    pub(crate) fn is_directly_in(&self, schema: &str) -> bool {
        let path = self.path();
        path.schema == Some(schema) && path.table.is_none()
    }
}

/// The kind and the full name, such as ``column `public.users.id` ``.
impl fmt::Display for Entity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} `{}`", self.kind(), self.full_name())
    }
}

/// A Postgres schema. `public` has no entry, because every database has it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SchemaEntity {
    pub(crate) name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EnumEntity {
    pub(crate) schema: String,
    pub(crate) name: String,
    /// The labels, in the order in which Postgres sorts them.
    pub(crate) values: Vec<String>,
}

impl EnumEntity {
    /// Whether `column` has this enum as its type, or an array of it.
    pub(crate) fn is_type_of(&self, column: &ColumnEntity) -> bool {
        column.type_schema.as_ref() == Some(&self.schema) && column.sql_type == self.name
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TableEntity {
    pub(crate) schema: String,
    pub(crate) name: String,
    /// Always false: row level security is out of scope.
    pub(crate) is_rls_enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ColumnEntity {
    pub(crate) schema: String,
    pub(crate) table: String,
    pub(crate) name: String,
    /// The Postgres type, without the brackets of an array. For an enum it is the name.
    #[serde(rename = "type")]
    pub(crate) sql_type: String,
    /// The schema of an enum, `public` included. `None` for any other type.
    pub(crate) type_schema: Option<String>,
    pub(crate) not_null: bool,
    /// How many dimensions an array has, 0 for any other type.
    pub(crate) dimensions: usize,
    /// The default as SQL.
    pub(crate) default: Option<String>,
    pub(crate) generated: Option<GeneratedEntity>,
    pub(crate) identity: Option<IdentityEntity>,
}

/// How Postgres computes a generated column.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GeneratedEntity {
    /// The expression as SQL.
    #[serde(rename = "as")]
    pub(crate) expression: String,
    #[serde(rename = "type")]
    pub(crate) generated_type: GeneratedType,
}

/// Postgres computes the value when a row is written. Since version 18 it also has columns
/// that are computed when they are read, which Drizzle does not support.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum GeneratedType {
    Stored,
}

/// The sequence of an identity column. Its numbers are texts in the file, as Drizzle
/// writes them, because JavaScript cannot hold every `bigint`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IdentityEntity {
    pub(crate) name: String,
    #[serde(rename = "type")]
    pub(crate) identity_type: IdentityType,
    pub(crate) increment: String,
    pub(crate) min_value: String,
    pub(crate) max_value: String,
    pub(crate) start_with: String,
    pub(crate) cache: i64,
    pub(crate) cycle: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum IdentityType {
    Always,
    ByDefault,
}

impl ColumnEntity {
    /// The type for an error message, such as `varchar(10)[]` or `public.order_status`.
    pub(crate) fn full_type(&self) -> String {
        let brackets = self.brackets();
        match &self.type_schema {
            Some(schema) => format!("{schema}.{}{brackets}", self.sql_type),
            None => format!("{}{brackets}", self.sql_type),
        }
    }

    /// The `[]` of an array. Postgres has at most 6 dimensions, and a broken file can say more.
    pub(crate) fn brackets(&self) -> String {
        "[]".repeat(self.dimensions.min(6))
    }

    pub(crate) fn is_enum(&self) -> bool {
        self.type_schema.is_some()
    }

    pub(crate) fn is_serial(&self) -> bool {
        let serials = ["smallserial", "serial", "bigserial"];
        !self.is_enum() && serials.contains(&self.sql_type.to_ascii_lowercase().as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IndexEntity {
    pub(crate) schema: String,
    pub(crate) table: String,
    pub(crate) name: String,
    /// Whether the name was given, and is not the default `orders_status_index`.
    pub(crate) name_explicit: bool,
    pub(crate) columns: Vec<IndexColumn>,
    pub(crate) is_unique: bool,
    /// The condition of a partial index.
    #[serde(rename = "where")]
    pub(crate) condition: Option<String>,
    /// The storage parameters, `fillfactor=70, fastupdate=off`, or an empty text.
    #[serde(rename = "with")]
    pub(crate) storage_parameters: String,
    pub(crate) method: String,
    /// Always false: a migration runs in a transaction, where Postgres refuses
    /// `create index concurrently`.
    pub(crate) concurrently: bool,
}

/// One key of an index, a column or an expression.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IndexColumn {
    /// The name of the column, or the expression as SQL.
    pub(crate) value: String,
    pub(crate) is_expression: bool,
    pub(crate) asc: bool,
    pub(crate) nulls_first: bool,
    /// `null` in the file: an operator class is a part of an expression.
    pub(crate) opclass: (),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ForeignKeyEntity {
    pub(crate) schema: String,
    pub(crate) table: String,
    pub(crate) name: String,
    /// Whether the name was given, and is not the default
    /// `lines_order_id_orders_id_fkey`.
    pub(crate) name_explicit: bool,
    pub(crate) columns: Vec<String>,
    pub(crate) schema_to: String,
    pub(crate) table_to: String,
    pub(crate) columns_to: Vec<String>,
    /// `NO ACTION`, `CASCADE` and so on, as in SQL.
    pub(crate) on_update: String,
    pub(crate) on_delete: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PrimaryKeyEntity {
    pub(crate) schema: String,
    pub(crate) table: String,
    pub(crate) name: String,
    /// Whether the name was given, and is not the default `orders_pkey`.
    pub(crate) name_explicit: bool,
    pub(crate) columns: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UniqueConstraintEntity {
    pub(crate) schema: String,
    pub(crate) table: String,
    pub(crate) name: String,
    /// Whether the name was given, and is not the default `users_email_key`.
    pub(crate) name_explicit: bool,
    pub(crate) columns: Vec<String>,
    pub(crate) nulls_not_distinct: bool,
}

impl UniqueConstraintEntity {
    /// Whether `create table` makes only one constraint of this one and `other`.
    pub(crate) fn repeats(&self, other: &Self) -> bool {
        (&self.schema, &self.table) == (&other.schema, &other.table)
            && self.columns == other.columns
            && self.nulls_not_distinct == other.nulls_not_distinct
    }

    /// Whether `create table` makes only one constraint of this one and `key`.
    pub(crate) fn repeats_key(&self, key: &PrimaryKeyEntity) -> bool {
        (&self.schema, &self.table) == (&key.schema, &key.table)
            && self.columns == key.columns
            && !self.nulls_not_distinct
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CheckEntity {
    pub(crate) schema: String,
    pub(crate) table: String,
    pub(crate) name: String,
    /// The condition as SQL.
    pub(crate) value: String,
}

/// A sequence that belongs to no column. Its numbers are texts, as in [`IdentityEntity`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SequenceEntity {
    pub(crate) schema: String,
    pub(crate) name: String,
    pub(crate) increment_by: String,
    pub(crate) min_value: String,
    pub(crate) max_value: String,
    pub(crate) start_with: String,
    pub(crate) cache_size: i64,
    pub(crate) cycle: bool,
}

/// A view that the schema gives a query.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ViewEntity {
    pub(crate) schema: String,
    pub(crate) name: String,
    /// The query as SQL.
    pub(crate) definition: String,
    pub(crate) with: Option<ViewOptionsEntity>,
    /// `true` or `null`, as in Drizzle.
    pub(crate) with_no_data: Option<bool>,
    /// The table access method.
    pub(crate) using: Option<String>,
    pub(crate) tablespace: Option<String>,
    pub(crate) materialized: bool,
}

impl ViewEntity {
    /// What the view is called in SQL. The word of an error message is [`Entity::kind`].
    pub(crate) fn sql_kind(&self) -> &'static str {
        if self.materialized {
            "MATERIALIZED VIEW"
        } else {
            "VIEW"
        }
    }
}
