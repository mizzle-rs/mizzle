//! [`Index`]: an index of a table in the schema, Drizzle's `index(..)` and
//! `uniqueIndex(..)` (`drizzle-orm/src/pg-core/indexes.ts`).

use core::fmt::Display;

use super::text_in_table;
use crate::type_rules::{OnlyKeys, WithOptions};
use crate::{Column, Condition, Expr, OrderBy, Sql, and};

/// An index with options, for
/// [`TableDefinition::index`](crate::TableDefinition::index). An index without
/// options needs only its keys: `define(orders).index(orders.status)`.
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::{Index, define};
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i64,
///     email: String,
///     deleted_at: Option<i64>,
/// }
///
/// // create unique index "users_email_idx" on "users" (lower("email"))
/// //   where ("deleted_at" is null)
/// let _ = define(users).index(
///     Index::on(sql!(String, "lower({})", users.email))
///         .name("users_email_idx")
///         .unique()
///         .where_(is_null(users.deleted_at)),
/// );
/// ```
#[derive(Debug, Clone)]
#[must_use = "an index does nothing until it is passed to `TableDefinition::index`"]
pub struct Index<T> {
    definition: SchemaIndex,
    condition: Condition<T>,
}

impl<T> Index<T> {
    /// An index on a column, an expression, a sort key, or a tuple of them
    /// ([`IndexKeys`]).
    pub fn on(keys: impl IndexKeys<T>) -> Self {
        let mut definition = SchemaIndex {
            name: None,
            unique: false,
            keys: Vec::new(),
            method: "btree",
            storage_parameters: Vec::new(),
            condition: None,
        };
        keys.append_to(&mut definition.keys);
        Self {
            definition,
            condition: and([]),
        }
    }

    /// Names the index, instead of the default `orders_status_index`. An index on
    /// an expression has no default name.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.definition.name = Some(name.into());
        self
    }

    /// Refuses two rows with the same keys. With [`where_`](Self::where_), only
    /// among the rows that match.
    ///
    /// For plain columns of every row, prefer
    /// [`TableDefinition::unique`](crate::TableDefinition::unique).
    pub fn unique(mut self) -> Self {
        self.definition.unique = true;
        self
    }

    /// The index method, such as `gin`, instead of the default `btree`.
    pub fn using(mut self, method: &'static str) -> Self {
        self.definition.method = method;
        self
    }

    /// Adds a storage parameter: `with("fillfactor", 70)`.
    pub fn with(mut self, parameter: &'static str, value: impl Display) -> Self {
        let parameter = (parameter, value.to_string());
        self.definition.storage_parameters.push(parameter);
        self
    }

    /// Makes a partial index, of only the rows that match. A second call joins the
    /// first with `and`, and an empty condition adds nothing.
    ///
    /// Postgres uses a partial index for a query only when the query's own
    /// condition implies this one.
    pub fn where_(mut self, condition: Condition<T>) -> Self {
        self.condition = and([self.condition, condition]);
        self
    }
}

/// What [`TableDefinition::index`](crate::TableDefinition::index) takes for the
/// table `T`: the [keys](IndexKeys) of an index, or an [`Index`]. User code does
/// not need to name it.
///
/// `Form` is [`OnlyKeys`] or [`WithOptions`]. It is inferred.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not an index of `{T}`",
    label = "expected columns of `{T}`, or an `Index` on them"
)]
pub trait IntoIndex<T, Form> {
    /// The index without the type of its table.
    fn into_schema_index(self) -> SchemaIndex;
}

impl<T, Keys: IndexKeys<T>> IntoIndex<T, OnlyKeys> for Keys {
    fn into_schema_index(self) -> SchemaIndex {
        Index::on(self).into_schema_index()
    }
}

impl<T> IntoIndex<T, WithOptions> for Index<T> {
    fn into_schema_index(self) -> SchemaIndex {
        SchemaIndex {
            condition: self.condition.into_sql().map(text_in_table),
            ..self.definition
        }
    }
}

/// The keys of an index on the table `T`:
///
/// - a column, in ascending order.
/// - [`asc`](crate::asc) or [`desc`](crate::desc) of a column or an expression,
///   with [`nulls_first`](OrderBy::nulls_first) or
///   [`nulls_last`](OrderBy::nulls_last). It means the same as in `order_by`, so
///   the index can serve a query with that order.
/// - a [`sql!`](crate::sql!) that names its type, `sql!(String, "lower({})",
///   users.email)`. Postgres needs parentheses around an expression that is not a
///   function call: `sql!(i64, "({} + {})", orders.net, orders.tax)`. An operator
///   class goes after the column: `sql!(String, "{} text_pattern_ops",
///   users.name)`.
/// - a tuple of 1 to 12 of these.
///
/// ```
/// use mizzle::define;
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "orders")]
/// struct Order {
///     id: i64,
///     status: String,
///     created_at: i64,
/// }
///
/// // Serves `where status = $1 order by created_at desc`.
/// let _ = define(orders).index((orders.status, desc(orders.created_at)));
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a key of an index on `{T}`",
    label = "expected a column of `{T}`, `asc(..)`, `desc(..)`, a `sql!` expression, or a tuple of 1 to 12 of these"
)]
pub trait IndexKeys<T> {
    /// Appends the keys to `keys`.
    fn append_to(self, keys: &mut Vec<SchemaIndexKey>);
}

impl<T, V, K> IndexKeys<T> for Column<T, V, K> {
    fn append_to(self, keys: &mut Vec<SchemaIndexKey>) {
        keys.push(SchemaIndexKey {
            value: IndexedValue::ColumnName(self.name()),
            descending: false,
            nulls_first: false,
        });
    }
}

impl<T, V> IndexKeys<T> for Expr<V, T> {
    fn append_to(self, keys: &mut Vec<SchemaIndexKey>) {
        keys.push(SchemaIndexKey {
            value: indexed_value(self.into_sql().unwrap_or_default()),
            descending: false,
            nulls_first: false,
        });
    }
}

impl<T> IndexKeys<T> for OrderBy<T> {
    fn append_to(self, keys: &mut Vec<SchemaIndexKey>) {
        keys.push(SchemaIndexKey {
            value: indexed_value(self.key),
            descending: self.descending,
            // Postgres's default: nulls count as larger than any value.
            nulls_first: self.nulls_first.unwrap_or(self.descending),
        });
    }
}

fn indexed_value(key: Sql) -> IndexedValue {
    match key.as_column_name() {
        Some(name) => IndexedValue::ColumnName(name),
        None => IndexedValue::Expression(text_in_table(key)),
    }
}

// `IndexKeys` for tuples of 1 to 12 keys. Each element is `index Key`.
macro_rules! tuple_index_keys {
    ($($index:tt $key:ident),+) => {
        impl<T, $($key: IndexKeys<T>),+> IndexKeys<T> for ($($key,)+) {
            fn append_to(self, keys: &mut Vec<SchemaIndexKey>) {
                $(self.$index.append_to(keys);)+
            }
        }
    };
}

tuple_index_keys!(0 K0);
tuple_index_keys!(0 K0, 1 K1);
tuple_index_keys!(0 K0, 1 K1, 2 K2);
tuple_index_keys!(0 K0, 1 K1, 2 K2, 3 K3);
tuple_index_keys!(0 K0, 1 K1, 2 K2, 3 K3, 4 K4);
tuple_index_keys!(0 K0, 1 K1, 2 K2, 3 K3, 4 K4, 5 K5);
tuple_index_keys!(0 K0, 1 K1, 2 K2, 3 K3, 4 K4, 5 K5, 6 K6);
tuple_index_keys!(0 K0, 1 K1, 2 K2, 3 K3, 4 K4, 5 K5, 6 K6, 7 K7);
tuple_index_keys!(0 K0, 1 K1, 2 K2, 3 K3, 4 K4, 5 K5, 6 K6, 7 K7, 8 K8);
tuple_index_keys!(0 K0, 1 K1, 2 K2, 3 K3, 4 K4, 5 K5, 6 K6, 7 K7, 8 K8, 9 K9);
tuple_index_keys!(0 K0, 1 K1, 2 K2, 3 K3, 4 K4, 5 K5, 6 K6, 7 K7, 8 K8, 9 K9, 10 K10);
tuple_index_keys!(0 K0, 1 K1, 2 K2, 3 K3, 4 K4, 5 K5, 6 K6, 7 K7, 8 K8, 9 K9, 10 K10, 11 K11);

/// An [`Index`] of a [`SchemaTable`](crate::SchemaTable), as `mizzle-kit`
/// reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SchemaIndex {
    /// The name from [`Index::name`], or `None` for the default one.
    pub name: Option<String>,
    /// Whether two rows cannot have the same keys.
    pub unique: bool,
    /// What the index is on, in order.
    pub keys: Vec<SchemaIndexKey>,
    /// The index method, such as `btree`.
    pub method: &'static str,
    /// The names and values from [`Index::with`].
    pub storage_parameters: Vec<(&'static str, String)>,
    /// The condition of a partial index as SQL. It names columns without their
    /// table, and its values are literals.
    pub condition: Option<String>,
}

/// One key of a [`SchemaIndex`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SchemaIndexKey {
    /// The column or the expression.
    pub value: IndexedValue,
    /// Whether the order is descending.
    pub descending: bool,
    /// Whether nulls come before the values.
    pub nulls_first: bool,
}

/// What a [`SchemaIndexKey`] is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexedValue {
    /// A column, by its SQL name. Not called `Column`, because rustc would then
    /// write `mizzle::Column` in every error.
    ColumnName(&'static str),
    /// An expression as SQL, written like [`SchemaIndex::condition`].
    Expression(String),
}
