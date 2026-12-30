//! [`References`]: what a foreign key references, Drizzle's `foreignKey(..)`
//! (`drizzle-orm/src/pg-core/foreign-keys.ts`).

use core::marker::PhantomData;

use crate::KeyColumns;
use crate::type_rules::{OnlyKeys, WithOptions};

/// The columns that a foreign key references, with options, for
/// [`TableDefinition::foreign_key`](crate::TableDefinition::foreign_key). A
/// foreign key without options needs only the columns:
/// `define(lines).foreign_key(lines.order_id, orders.id)`.
///
/// `F` is the table of the columns, and `V` the tuple of their types.
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::{References, ReferentialAction, define};
///
/// #[derive(Table)]
/// #[table(name = "orders")]
/// struct Order {
///     #[column(primary_key)]
///     id: i64,
/// }
///
/// #[derive(Table)]
/// #[table(name = "lines")]
/// struct Line {
///     order_id: i64,
/// }
///
/// let _ = define(lines).foreign_key(
///     lines.order_id,
///     References::to(orders.id)
///         .name("lines_order_fk")
///         .on_delete(ReferentialAction::Cascade),
/// );
/// ```
#[derive(Debug, Clone)]
#[must_use = "a reference does nothing until it is passed to `TableDefinition::foreign_key`"]
pub struct References<F, V> {
    pub(super) columns: Vec<&'static str>,
    pub(super) name: Option<String>,
    pub(super) on_update: ReferentialAction,
    pub(super) on_delete: ReferentialAction,
    types: PhantomData<fn() -> (F, V)>,
}

impl<F, V> References<F, V> {
    /// References a column, or a tuple of 1 to 12 columns of one table. Postgres
    /// needs a primary key or a unique constraint on exactly these columns.
    pub fn to(columns: impl KeyColumns<F, V>) -> Self {
        Self {
            columns: columns.column_names(),
            name: None,
            on_update: ReferentialAction::NoAction,
            on_delete: ReferentialAction::NoAction,
            types: PhantomData,
        }
    }

    /// Names the foreign key, instead of the default
    /// `lines_order_id_orders_id_fkey`.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// What happens to a row when the row that it references gets another key.
    pub fn on_update(mut self, action: ReferentialAction) -> Self {
        self.on_update = action;
        self
    }

    /// What happens to a row when the row that it references is deleted.
    pub fn on_delete(mut self, action: ReferentialAction) -> Self {
        self.on_delete = action;
        self
    }
}

/// What a foreign key does with its rows when the row that they reference is
/// deleted or gets another key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReferentialAction {
    /// The delete or update fails. The default.
    #[default]
    NoAction,
    /// The delete or update fails, also when the constraint is deferred.
    Restrict,
    /// The rows are deleted too, or get the new key.
    Cascade,
    /// The columns of the foreign key become `NULL`. For a column that is
    /// `not null`, the delete or update fails.
    SetNull,
    /// The columns of the foreign key get their default.
    SetDefault,
}

/// What [`TableDefinition::foreign_key`](crate::TableDefinition::foreign_key)
/// can reference in the table `F`: its [columns](KeyColumns), or
/// [`References`] to them. User code does not need to name it.
///
/// `V` is the tuple of the columns' types, and `Form` is [`OnlyKeys`] or
/// [`WithOptions`]. Both are inferred.
#[diagnostic::on_unimplemented(
    message = "a foreign key cannot reference `{Self}`",
    label = "expected a column, a tuple of 1 to 12 columns of one table, or `References::to(..)`",
    note = "a foreign key has as many columns as it references"
)]
pub trait ForeignKeyTarget<F, V, Form> {
    /// The columns with the options of the foreign key.
    fn into_references(self) -> References<F, V>;
}

impl<F, V, C: KeyColumns<F, V>> ForeignKeyTarget<F, V, OnlyKeys> for C {
    fn into_references(self) -> References<F, V> {
        References::to(self)
    }
}

impl<F, V> ForeignKeyTarget<F, V, WithOptions> for References<F, V> {
    fn into_references(self) -> Self {
        self
    }
}

/// A foreign key of a [`SchemaTable`](crate::SchemaTable), as `mizzle-kit`
/// reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SchemaForeignKey {
    /// The name from [`References::name`], or `None` for the default one.
    pub name: Option<String>,
    /// The columns of the table itself.
    pub columns: Vec<&'static str>,
    /// The Postgres schema of the referenced table, as
    /// [`Table::SCHEMA`](crate::Table::SCHEMA).
    pub schema_to: Option<&'static str>,
    /// The referenced table.
    pub table_to: &'static str,
    /// The referenced columns.
    pub columns_to: Vec<&'static str>,
    /// What an update of a referenced key does.
    pub on_update: ReferentialAction,
    /// What a delete of a referenced row does.
    pub on_delete: ReferentialAction,
}
