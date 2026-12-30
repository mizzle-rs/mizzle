//! [`Schema`]: the tables, views and sequences of a service, for its migrations.
//! [`define`] adds what belongs to a whole table and not to one column, the third
//! argument of Drizzle's `pgTable`.
//!
//! This module only holds the list. `mizzle-kit` turns it into a snapshot.
//!
//! A [`Sequence`] belongs to no table, and a [`View`] has a query. Each kind of
//! constraint has its file: `index`, `foreign_key` and `unique_constraint`. A short
//! form such as `.index(orders.status)` and a form with options,
//! `.index(Index::on(orders.status).unique())`, go to the same method, through a
//! trait such as [`IntoIndex`]. The type `T` of the table stays until then, so a
//! column of another table does not compile. What `mizzle-kit` reads has no types:
//! [`Sequence`], and the structs whose names start with `Schema`.

mod foreign_key;
mod index;
mod key_columns;
mod sequence;
mod unique_constraint;
mod view;
mod view_options;

use core::marker::PhantomData;

use crate::type_rules::ReferencesTypes;
use crate::{Condition, Sql, StoredTable, TableInfo};

pub use foreign_key::{ForeignKeyTarget, References, ReferentialAction, SchemaForeignKey};
pub use index::{Index, IndexKeys, IndexedValue, IntoIndex, SchemaIndex, SchemaIndexKey};
pub use key_columns::KeyColumns;
pub use sequence::Sequence;
pub use unique_constraint::{IntoUniqueConstraint, SchemaUniqueConstraint, UniqueConstraint};
pub use view::{MaterializedView, SchemaView, View, ViewQuery, ViewQueryText};
pub use view_options::{CheckOption, StorageParameters, VacuumIndexCleanup, ViewOptions};

/// The tables, views and sequences that the migrations of a service create.
///
/// Write it as a function of the service, `fn schema() -> Schema`, and pass it to
/// `mizzle-kit`. A Postgres schema and an enum need no line of their own: they follow
/// from the `#[table(schema = "..")]` of the tables and the `#[pg_enum(name = "..")]` of the
/// types of their columns. A [`View`], and a [`Sequence`] that no column owns, have a line.
///
/// ```
/// use mizzle::{Schema, Table, define};
///
/// #[derive(Table)]
/// #[table(schema = "shop", name = "orders")]
/// struct Order {
///     #[column(primary_key)]
///     id: i64,
/// }
///
/// #[derive(Table)]
/// #[table(name = "outbox")]
/// struct OutboxEvent {
///     #[column(primary_key)]
///     id: i64,
/// }
///
/// fn schema() -> Schema {
///     Schema::new()
///         .table(define(orders).primary_key_name("orders_pk"))
///         .table(outbox)
/// }
///
/// assert_eq!(schema().tables().len(), 2);
/// ```
#[derive(Debug, Clone, Default)]
pub struct Schema {
    tables: Vec<SchemaTable>,
    views: Vec<SchemaView>,
    sequences: Vec<Sequence>,
}

impl Schema {
    /// A schema without tables.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            tables: Vec::new(),
            views: Vec::new(),
            sequences: Vec::new(),
        }
    }

    /// Adds a table: a table value such as `orders`, or a [`define`] of one.
    #[must_use]
    pub fn table(mut self, table: impl IntoSchemaTable) -> Self {
        self.tables.push(table.into_schema_table());
        self
    }

    /// Adds a [`View`] or a [`MaterializedView`]. A struct with `#[table(view)]` that is not
    /// added describes a view that exists already, Drizzle's `.existing()`: no migration
    /// creates, changes or drops it.
    ///
    /// The order of the views does not matter when one reads another.
    #[must_use]
    pub fn view(mut self, view: impl Into<SchemaView>) -> Self {
        self.views.push(view.into());
        self
    }

    /// Adds a [`Sequence`]. The sequence of an identity column or a serial belongs to its
    /// column, and is not added here.
    #[must_use]
    pub fn sequence(mut self, sequence: Sequence) -> Self {
        self.sequences.push(sequence);
        self
    }

    /// The tables, in the order in which they were added.
    #[must_use]
    pub fn tables(&self) -> &[SchemaTable] {
        &self.tables
    }

    /// The views, in the order in which they were added.
    #[must_use]
    pub fn views(&self) -> &[SchemaView] {
        &self.views
    }

    /// The sequences, in the order in which they were added.
    pub fn sequences(&self) -> &[Sequence] {
        &self.sequences
    }
}

/// One table of a [`Schema`], as `mizzle-kit` reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SchemaTable {
    /// The name and the columns.
    pub info: TableInfo,
    /// The name of the primary key, from
    /// [`primary_key_name`](TableDefinition::primary_key_name). `None` for the
    /// default, `orders_pkey`.
    pub primary_key_name: Option<String>,
    /// From [`index`](TableDefinition::index).
    pub indexes: Vec<SchemaIndex>,
    /// From [`foreign_key`](TableDefinition::foreign_key).
    pub foreign_keys: Vec<SchemaForeignKey>,
    /// From [`unique`](TableDefinition::unique).
    pub unique_constraints: Vec<SchemaUniqueConstraint>,
    /// From [`check`](TableDefinition::check).
    pub checks: Vec<SchemaCheck>,
}

/// A check of a [`SchemaTable`], as `mizzle-kit` reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SchemaCheck {
    /// The name of the constraint.
    pub name: String,
    /// The condition as SQL. It names columns without their table, and its values
    /// are literals.
    pub condition: String,
}

/// What [`Schema::table`] takes: a table value, or a [`define`] of one. User code
/// does not need to name it.
///
/// ```
/// use mizzle::{IntoSchemaTable, Table};
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
/// }
///
/// assert_eq!(users.into_schema_table().info.name, "users");
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a table that a migration can create",
    label = "expected a table, or `define(table)`",
    note = "a struct with `#[table(view)]` or `#[table(subquery)]` can only be read"
)]
pub trait IntoSchemaTable {
    /// The table without its type.
    fn into_schema_table(self) -> SchemaTable;
}

impl<T: StoredTable> IntoSchemaTable for T {
    fn into_schema_table(self) -> SchemaTable {
        define(self).into_schema_table()
    }
}

impl<T> IntoSchemaTable for TableDefinition<T> {
    fn into_schema_table(self) -> SchemaTable {
        self.definition
    }
}

/// Starts the definition of what belongs to a whole table: its indexes, foreign
/// keys, unique constraints and checks. Pass the result to [`Schema::table`].
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::{Schema, define};
///
/// #[derive(Table)]
/// #[table(name = "orders")]
/// struct Order {
///     #[column(primary_key)]
///     id: i64,
///     number: String,
///     status: String,
///     created_at: i64,
///     version: i64,
/// }
///
/// #[derive(Table)]
/// #[table(name = "lines")]
/// struct Line {
///     order_id: i64,
/// }
///
/// let schema = Schema::new()
///     .table(
///         define(orders)
///             .index((orders.status, orders.created_at))
///             .unique(orders.number)
///             .check("orders_version_check", gte(orders.version, 0)),
///     )
///     .table(define(lines).foreign_key(lines.order_id, orders.id));
///
/// assert_eq!(schema.tables()[0].checks[0].condition, r#""version" >= 0"#);
/// ```
///
/// A column of another table does not compile, and neither does a foreign key
/// between columns of two types.
pub fn define<T: StoredTable>(_table: T) -> TableDefinition<T> {
    TableDefinition {
        definition: SchemaTable {
            info: TableInfo::of::<T>(),
            primary_key_name: None,
            indexes: Vec::new(),
            foreign_keys: Vec::new(),
            unique_constraints: Vec::new(),
            checks: Vec::new(),
        },
        table: PhantomData,
    }
}

/// What a migration knows about the table `T` besides its columns. Made by
/// [`define`].
#[derive(Debug, Clone)]
#[must_use = "a definition does nothing until it is passed to `Schema::table`"]
pub struct TableDefinition<T> {
    definition: SchemaTable,
    table: PhantomData<fn() -> T>,
}

impl<T> TableDefinition<T> {
    /// Names the primary key, instead of the default `orders_pkey`. Its columns are
    /// those with `#[column(primary_key)]`, and a table without one is refused when
    /// a migration is generated.
    ///
    /// Drizzle's `primaryKey({ name: 'orders_pk', columns: [..] })`.
    pub fn primary_key_name(mut self, name: impl Into<String>) -> Self {
        self.definition.primary_key_name = Some(name.into());
        self
    }

    /// Adds an index: its keys, such as `orders.status` or
    /// `(orders.status, desc(orders.created_at))`, or an [`Index`] for a unique or
    /// partial one, or one with a name.
    ///
    /// Drizzle's `index().on(..)` and `uniqueIndex().on(..)`. The default name is
    /// Drizzle's too: `orders_status_created_at_index`.
    pub fn index<Form>(mut self, index: impl IntoIndex<T, Form>) -> Self {
        self.definition.indexes.push(index.into_schema_index());
        self
    }

    /// Adds a unique constraint: a column, a tuple of columns, or a
    /// [`UniqueConstraint`] for one with a name.
    ///
    /// Drizzle's `.unique()` of a column and `unique().on(..)` of a table. The
    /// default name is `users_email_key`, and for several columns
    /// `users_name_age_unique`. A constraint on the columns of the primary key, or on
    /// those of another unique constraint, is refused when a migration is generated.
    pub fn unique<Form>(mut self, constraint: impl IntoUniqueConstraint<T, Form>) -> Self {
        let constraint = constraint.into_schema_unique_constraint();
        self.definition.unique_constraints.push(constraint);
        self
    }

    /// Adds a foreign key from `columns` of this table to `target`: a column of a
    /// table, a tuple of its columns, or [`References`] for one with a name or an
    /// action such as `on delete cascade`.
    ///
    /// The columns on both sides have the same types, where either can be an
    /// `Option`. Drizzle's `.references(() => orders.id)` and `foreignKey(..)`. The
    /// default name is `lines_order_id_orders_id_fkey`.
    pub fn foreign_key<V, F: StoredTable, W, Form>(
        mut self,
        columns: impl KeyColumns<T, V>,
        target: impl ForeignKeyTarget<F, W, Form>,
    ) -> Self
    where
        V: ReferencesTypes<W>,
    {
        let references = target.into_references();
        self.definition.foreign_keys.push(SchemaForeignKey {
            name: references.name,
            columns: columns.column_names(),
            schema_to: F::SCHEMA,
            table_to: F::NAME,
            columns_to: references.columns,
            on_update: references.on_update,
            on_delete: references.on_delete,
        });
        self
    }

    /// Adds a check: Postgres refuses a row for which `condition` is false. A
    /// `NULL` passes. The condition can use only columns of the table, and no
    /// subquery.
    ///
    /// Drizzle's `check('orders_version_check', ..)`.
    pub fn check(mut self, name: impl Into<String>, condition: Condition<T>) -> Self {
        self.definition.checks.push(SchemaCheck {
            name: name.into(),
            condition: text_in_table(condition.into_sql().unwrap_or_default()),
        });
        self
    }
}

/// The text of `sql` inside the definition of a table: columns without their
/// table, and values as literals.
fn text_in_table(mut sql: Sql) -> String {
    sql.unqualify_columns();
    sql.into_text_without_params()
}
