//! [`UniqueConstraint`]: Drizzle's `unique(..)`, on a column or on a table
//! (`drizzle-orm/src/pg-core/unique-constraint.ts`).

use core::marker::PhantomData;

use crate::KeyColumns;
use crate::type_rules::{OnlyKeys, WithOptions};

/// A unique constraint with options, for
/// [`TableDefinition::unique`](crate::TableDefinition::unique). One without
/// options needs only its columns: `define(users).unique(users.email)`.
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::{UniqueConstraint, define};
///
/// #[derive(Table)]
/// #[table(name = "prices")]
/// struct Price {
///     product_id: i64,
///     country: Option<String>,
/// }
///
/// // One price without a country for each product.
/// let _ = define(prices).unique(
///     UniqueConstraint::on((prices.product_id, prices.country))
///         .name("prices_product_country_key")
///         .nulls_not_distinct(),
/// );
/// ```
#[derive(Debug, Clone)]
#[must_use = "a constraint does nothing until it is passed to `TableDefinition::unique`"]
pub struct UniqueConstraint<T> {
    definition: SchemaUniqueConstraint,
    table: PhantomData<fn() -> T>,
}

impl<T> UniqueConstraint<T> {
    /// Refuses two rows with the same values in a column, or in a tuple of 1 to 12
    /// columns.
    pub fn on<V>(columns: impl KeyColumns<T, V>) -> Self {
        Self {
            definition: SchemaUniqueConstraint {
                name: None,
                columns: columns.column_names(),
                nulls_not_distinct: false,
            },
            table: PhantomData,
        }
    }

    /// Names the constraint, instead of the default: `users_email_key`, and for
    /// several columns `users_name_age_unique`.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.definition.name = Some(name.into());
        self
    }

    /// Counts two `NULL`s as the same value. Without this, any number of rows can
    /// have a `NULL`.
    pub fn nulls_not_distinct(mut self) -> Self {
        self.definition.nulls_not_distinct = true;
        self
    }
}

/// What [`TableDefinition::unique`](crate::TableDefinition::unique) takes for the
/// table `T`: its [columns](KeyColumns), or a [`UniqueConstraint`]. User code does
/// not need to name it.
///
/// `Form` is [`OnlyKeys`] with the types of the columns, or [`WithOptions`]. It is
/// inferred.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a unique constraint of `{T}`",
    label = "expected columns of `{T}`, or a `UniqueConstraint` on them",
    note = "an expression needs a unique index: `.index(Index::on(sql!(..)).name(\"..\").unique())`"
)]
pub trait IntoUniqueConstraint<T, Form> {
    /// The constraint without the type of its table.
    fn into_schema_unique_constraint(self) -> SchemaUniqueConstraint;
}

impl<T, V, C: KeyColumns<T, V>> IntoUniqueConstraint<T, OnlyKeys<V>> for C {
    fn into_schema_unique_constraint(self) -> SchemaUniqueConstraint {
        UniqueConstraint::on(self).definition
    }
}

impl<T> IntoUniqueConstraint<T, WithOptions> for UniqueConstraint<T> {
    fn into_schema_unique_constraint(self) -> SchemaUniqueConstraint {
        self.definition
    }
}

/// A [`UniqueConstraint`] of a [`SchemaTable`](crate::SchemaTable), as
/// `mizzle-kit` reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SchemaUniqueConstraint {
    /// The name from [`UniqueConstraint::name`], or `None` for the default one.
    pub name: Option<String>,
    /// The columns, in order.
    pub columns: Vec<&'static str>,
    /// Whether two `NULL`s count as the same value.
    pub nulls_not_distinct: bool,
}
