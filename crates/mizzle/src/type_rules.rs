//! Traits that exist only so the compiler checks queries.
//!
//! Two mistakes must fail to compile: a column of a table that is not in the
//! query's FROM clause, and a column compared with a value of another type. The
//! traits carry `#[diagnostic::on_unimplemented]`, so the first line of the
//! error names the mistake instead of the trait.
//!
//! Code outside this module only repeats the bounds: a function that takes a
//! column adds `T: InScope<S, I>`, with `I` as one more generic parameter. The
//! last section shows such a function.
//!
//! **Use these items only in such bounds.** They are public because the compiler
//! needs them in the signatures of other public items. Their names, methods and
//! type parameters can change in any release, also in one that breaks nothing
//! else, so do not implement or call them.
//!
//! # Tables in scope
//!
//! Every query carries its FROM set as a type parameter `S`:
//! `select(()).from(orders)` is a `Select<OrderTable>`, and its `where_` takes
//! a `Condition<OrderTable>`. A condition such as `eq(column, value)` is
//! generic over `S`, so Rust infers `S` from the place the condition is used.
//! `eq` requires the column's table `T` to implement [`InScope<S, I>`]: "`T` is
//! in the FROM set `S`, at position `I`".
//!
//! A FROM set is one table `T`, or a tuple such as `(A, Option<B>, C)` after
//! joins (see [`FromSet`](crate::FromSet)). `Option` does not change which
//! columns are in scope, only what a listed column reads as
//! ([`InScope::Joined`]). An [alias](crate::Alias) is a table type of its own
//! (`UserTable<Customer>`), so a self-join holds two different types and each
//! column matches one place.
//!
//! The position marker [`At<N>`](At) tells the impls for each place apart, so
//! they do not overlap. They also shape the error: because more
//! than one impl could match, Rust cannot guess `S` from the column alone,
//! takes it from `where_`, and then reports the custom message instead of
//! `mismatched types`.
//!
//! A subquery has a FROM set of its own. When it names a table `O` of the query
//! around it, that is a [`Correlated<S, O>`](crate::Correlated): the columns of
//! `S` are in scope at [`Own<I>`](Own), the ones of `O` at [`Outer<I>`](Outer).
//! The query that takes the subquery checks with [`OuterTables`] that `O` is in
//! scope there. The subquery itself does not know the joins around it, so a column
//! of `O` in its list always reads as an `Option`. In FROM and in a CTE a subquery
//! cannot name outer tables ([`NoOuterTables`]), except after `lateral`. The
//! condition of [`with_many`](crate::Select::with_many) sees the tables of both
//! queries, so there `O` is the FROM set of the outer one.
//!
//! In a whole query written in [`sql!`](crate::sql!), [`SqlQuery`], every table
//! is in scope.
//!
//! # Column lists
//!
//! The column list of a select comes before `from`, so it is the one part that
//! is not checked where it stands. The type `C` of a `Select<S, D, C>`
//! remembers it, and every method that finishes the query requires
//! [`ListInScope<S, I>`]. A query that lists one column ([`OneColumn`]) can
//! stand for one value of another query. [`with_many`](crate::Select::with_many)
//! puts the list `C` into a [`WithMany`](crate::WithMany), which adds a list of rows
//! to each row.
//!
//! # Comparisons
//!
//! A `Column<T, V>` holds values of type `V`. The left side of a condition is a
//! [`ColumnOrExpr<V, S, I>`]: a column, or an expression such as
//! [`count()`](crate::count). The aggregates take one too. The right side is an
//! [`Operand<V, S, I>`]: a value of type `V`, a `&str` for a `String` column, a
//! column of a table in scope, an expression, or a subquery that lists one
//! column ([`ComparableRows`]). Whether a column is an `Option` does not
//! matter.
//!
//! The right side of [`in_array`](crate::in_array) is an [`InArrayList`], and
//! that of an array operator an [`ArrayOperand`]. Both can be a list of values
//! or a query, and [`RightSide`] tells the two apart.
//!
//! The arguments of [`sql!`](crate::sql!) are [`SqlArg<S, I>`]s. That checks
//! the scope of a column, but there is no type `V` to match.
//!
//! Some operators need a certain type of column: `like` and the text functions
//! [`Text`], the array operators [`Array`], and `sum` and `avg` [`Summable`],
//! which also names the type of the result.
//!
//! # Writes
//!
//! The value set on a column of type `V` is a [`ColumnValue<V, S>`], which is
//! as strict as a comparison. An update can also copy a column of a table in
//! its scope, which the marker [`Copied`] tells apart: an inserted row cannot
//! read a column. The query of an `insert ... select` writes several columns at
//! once, and [`FillsColumns`] compares its list with that of the insert.
//!
//! A column that Postgres generates can be read, but not written. The type `K`
//! of a `Column<T, V, K>` says so: [`Writable`], [`WritableWithDefault`],
//! [`GeneratedIdentity`] or [`GeneratedExpression`]. Code that reads a column
//! takes any `K`. `set` requires [`Settable`], and the column list of an insert
//! [`Insertable<O>`], where `O` says whether the insert calls
//! `overriding_system_value`.
//!
//! The column list of an insert must have every column that needs a value: one
//! that is not an `Option` and has no default. The type of a column does not say
//! which column it is, so [`InsertBuilder::columns`](crate::InsertBuilder::columns)
//! compares two numbers in a `const` block: how many such columns the list has
//! ([`Insertable::HAS_DEFAULT`]), and how many the table has
//! ([`ColumnInfo::needs_value`](crate::ColumnInfo::needs_value)).
//!
//! # Subqueries and CTEs as tables
//!
//! A subquery in FROM is a table to the query around it, and its table type
//! says which rows it describes ([`DescribesRows`]). The same holds for a CTE,
//! whose table type is also a [`CteTable`]. A CTE of whole rows has the columns
//! of the stored table, under a [`CteAlias`](crate::CteAlias). [`StoredAlias`]
//! and [`RowsAlias`] say what each kind of alias may do.
//!
//! # Groups
//!
//! A group in a column list, such as `(cities.id, cities.name)`, reads as an
//! `Option` when all its columns are of one table that an outer join can leave
//! without a row. [`GroupTables`] finds out whether the columns share a table,
//! and [`GroupValue`] picks the type.
//!
//! # Clauses that go together
//!
//! After a set operator such as [`union`](crate::Select::union), only a few
//! clauses can follow ([`OneSelect`]), and both sides must return the same rows
//! ([`SameRows`]). `no_wait` and `skip_locked` exist only on a
//! [`RowLock`](crate::RowLock) that still [`Waits`], so a query cannot ask for
//! both. `limit` and `offset` take a [`RowLimit`].
//!
//! # Table definitions
//!
//! The [schema](crate::Schema) of a service adds indexes and constraints to its
//! tables. An index is given as its keys or as an [`Index`](crate::Index), and the
//! markers [`OnlyKeys`] and [`WithOptions`] tell the two apart. A foreign key has
//! the types of the columns that it references, compared one by one
//! ([`ReferencesTypes`], [`ReferencesType`]).
//!
//! # Placeholders
//!
//! A [`Placeholder<V>`](crate::Placeholder) goes where a `V` goes, so it has the
//! impls of a value: [`Operand`], [`ColumnValue`], [`SqlArg`] and [`RowLimit`],
//! and for a `Vec` also [`InArrayList`] and [`ArrayOperand`]. The type of a query
//! does not say which struct its placeholders belong to. That is checked when
//! the query is prepared, and is an error when it runs.
//!
//! # A condition in a function of your own
//!
//! User code names these traits only for a condition built away from its query:
//!
//! ```
//! use mizzle::prelude::*;
//! use mizzle::type_rules::InScope;
//!
//! #[derive(Table)]
//! #[table(name = "orders")]
//! struct Order {
//!     id: i64,
//!     status: String,
//! }
//!
//! /// Usable in any query whose FROM set contains `orders`.
//! fn placed<S, I>() -> Condition<S>
//! where
//!     OrderTable: InScope<S, I>,
//! {
//!     eq(orders.status, "placed")
//! }
//!
//! let (sql, _) = select(()).from(orders).where_(placed()).to_sql();
//! assert_eq!(sql, r#"select "id", "status" from "orders" where "orders"."status" = $1"#);
//! ```

// The files in the order of the sections above: `scope`, `column_list`,
// `operand` with `list_operand` and `value_type`, `write`, `named_rows`,
// `group`, `clauses`, `table_definition` with `field_types`. The trybuild cases in `tests/compile_fail/` lock the
// messages.
mod clauses;
mod column_list;
mod field_types;
mod group;
mod list_operand;
mod named_rows;
mod operand;
mod scope;
mod table_definition;
mod value_type;
mod write;

pub use clauses::{NeverWaits, OneSelect, RowLimit, SameOuterTables, SameRows, Waits};
pub use column_list::{ListInScope, Listed, OneColumn, Parent};
pub use field_types::FieldTypes;
pub use group::{AddTable, GroupField, GroupTables, GroupValue, NoTable, OneTable, SeveralTables};
pub use list_operand::{
    ArrayElement, ArrayOperand, InArrayList, ListedValues, OneArrayColumn, RightSide, SameElement,
};
pub use named_rows::{CteTable, DescribesRows, RowsAlias, StoredAlias};
pub(crate) use operand::sql_or_null;
pub use operand::{ColumnOrExpr, ComparableRows, Nested, Operand, Param, SqlArg, TableName};
pub use scope::{AnyTable, At, InScope, NoOuterTables, Outer, OuterTables, Own, SqlQuery};
pub use table_definition::{OnlyKeys, ReferencesType, ReferencesTypes, WithOptions};
pub use value_type::{Array, Summable, Text};
pub use write::{
    ColumnValue, Copied, FillsColumn, FillsColumns, GeneratedExpression, GeneratedIdentity,
    Insertable, ListedTypes, OverridingSystemValue, Settable, SystemValue, WholeRowOf, Writable,
    WritableWithDefault,
};
