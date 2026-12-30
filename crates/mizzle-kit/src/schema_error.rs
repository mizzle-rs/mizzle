//! [`SchemaError`]: why no migration can be generated from a schema.

use core::fmt;

/// The mistakes in a [`Schema`](mizzle::Schema), all of them at once, so that
/// one run shows everything to fix.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub struct SchemaError {
    mistakes: Vec<SchemaMistake>,
}

impl SchemaError {
    pub(crate) fn new(mistakes: Vec<SchemaMistake>) -> Self {
        Self { mistakes }
    }

    /// The mistakes, those of the tables first.
    #[must_use]
    pub fn mistakes(&self) -> &[SchemaMistake] {
        &self.mistakes
    }
}

impl fmt::Display for SchemaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the schema cannot be migrated:")?;
        for mistake in &self.mistakes {
            write!(f, "\n- {mistake}")?;
        }
        Ok(())
    }
}

/// One mistake in a [`Schema`](mizzle::Schema). A table is named with its
/// schema, such as `public.users`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum SchemaMistake {
    /// Two tables have the same name in one Postgres schema.
    #[error("table `{table}` is listed twice")]
    DuplicateTable {
        /// The table.
        table: String,
    },
    /// Two fields of a struct name the same column.
    #[error("table `{table}` has two columns named `{column}`")]
    DuplicateColumn {
        /// The table.
        table: String,
        /// The column.
        column: String,
    },
    /// Neither the attribute nor the Rust type of a field names a Postgres type.
    #[error(
        "column `{table}.{column}` has no Postgres type: add `#[column(sql_type = \"..\")]`, \
         or `SQL_TYPE` to the `IntoValue` impl of its Rust type"
    )]
    MissingSqlType {
        /// The table.
        table: String,
        /// The column.
        column: String,
    },
    /// Two Rust enums name the same Postgres enum, but have different labels.
    #[error(
        "two Rust enums are the Postgres enum `{name}`, with different labels: \
         `{}` and `{}`",
        labels.join("`, `"), other_labels.join("`, `")
    )]
    DifferentLabels {
        /// The enum with its schema, such as `public.order_status`.
        name: String,
        /// The labels of the first Rust enum.
        labels: Vec<String>,
        /// The labels of the other one.
        other_labels: Vec<String>,
    },
    /// An enum in `public` has the name of a Postgres type, which its columns would get.
    #[error(
        "Postgres has a type `{name}` of its own and would use it in place of the enum: \
         give the enum another name, or a schema with `#[pg_enum(schema = \"..\")]`"
    )]
    EnumNamedAsBuiltInType {
        /// The name of the enum.
        name: String,
    },
    /// An identity column has a type that Postgres cannot number.
    #[error(
        "column `{table}.{column}` is an identity column of the type `{sql_type}`: \
         Postgres needs `smallint`, `integer` or `bigint`"
    )]
    IdentityOfOtherType {
        /// The table.
        table: String,
        /// The column.
        column: String,
        /// The type of the column.
        sql_type: String,
    },
    /// Two constraints of a table have the same name. Postgres keeps primary keys,
    /// foreign keys, unique constraints and checks under one set of names.
    #[error("table `{table}` has two constraints named `{name}`")]
    DuplicateConstraint {
        /// The table.
        table: String,
        /// The name of the constraints.
        name: String,
    },
    /// A unique constraint has the columns of the primary key or of another unique
    /// constraint, in the same order. `create table` keeps one of the two without an error.
    ///
    /// A migration of an older version can have both. The next one then drops `name`, which can
    /// be the only one in the database, also as the name of the primary key. Before that
    /// migration runs, change its SQL to `RENAME CONSTRAINT` from `name` to `same_as`. When the
    /// database has only `same_as`, take the statement out.
    #[error(
        "table `{table}` has the unique constraint `{name}` on the columns of `{same_as}`: \
         remove it, because Postgres creates only one of them. If a migration has both already, \
         the next one drops `{name}`, which can be the only one in the database: look there \
         before you run it"
    )]
    RedundantUniqueConstraint {
        /// The table.
        table: String,
        /// The name of the unique constraint.
        name: String,
        /// The name of the primary key or the other unique constraint.
        same_as: String,
    },
    /// Two indexes have the same name in one Postgres schema, also on two tables.
    #[error(
        "schema `{schema}` has two indexes named `{name}`: \
         give one of them another name with `Index::on(..).name(..)`"
    )]
    DuplicateIndex {
        /// The Postgres schema.
        schema: String,
        /// The name of the indexes.
        name: String,
    },
    /// Two sequences have the same name in one Postgres schema.
    #[error("sequence `{sequence}` is listed twice")]
    DuplicateSequence {
        /// The sequence with its schema.
        sequence: String,
    },
    /// Two views, or a view and a table, have the same name in one Postgres schema.
    #[error("view `{view}` has the name of another view or table of the schema")]
    DuplicateView {
        /// The view with its schema.
        view: String,
    },
    /// The query of a view names its columns differently from the struct, so a query could
    /// not read them.
    #[error(
        "the query of the view `{view}` returns the columns `{}`, and its struct has `{}`: \
         name them with `as_(..)` in the query or `#[column(name = \"..\")]` in the struct",
        query_columns.join("`, `"), columns.join("`, `")
    )]
    OtherColumnsInView {
        /// The view with its schema.
        view: String,
        /// The columns of the struct.
        columns: Vec<String>,
        /// The columns that the query returns.
        query_columns: Vec<String>,
    },
    /// An index on an expression has no name. The default name is made of the names
    /// of columns.
    #[error(
        "table `{table}` has an index on `{expression}` without a name: \
         give it one with `Index::on(..).name(..)`"
    )]
    IndexWithoutName {
        /// The table.
        table: String,
        /// The first expression in the index, as SQL.
        expression: String,
    },
    /// `primary_key_name` on a table without a primary key.
    #[error(
        "table `{table}` has no primary key to name: add `#[column(primary_key)]` to its columns"
    )]
    NoPrimaryKeyToName {
        /// The table.
        table: String,
    },
}
