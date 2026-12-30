//! Which table types can name the rows of a subquery ([`DescribesRows`]) or of
//! a CTE ([`CteTable`]), and what each kind of alias stands for.

use crate::{Alias, CteAlias, Table, TableAlias};

/// The table type `Self` describes the rows of a subquery that decode into
/// `Row`, so it can name them in [`Select::as_`](crate::Select::as_).
///
/// `#[derive(Table)]` implements it:
///
/// - with `#[table(subquery)]`, for a list of columns with the types of the
///   struct's fields, in field order: `Row` is the tuple of these types.
/// - for every [alias](RowsAlias) of a table, for whole rows of the table:
///   `Row` is the struct.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not describe the rows of this subquery, `{Row}`",
    label = "the struct's fields must have the types of the listed columns, in list order",
    note = "a column of an outer table, named with `.correlated_with(table)`, is an `Option`",
    note = "whole rows of a table are named by an alias of the table: `query.as_(table.alias::<Name>())`"
)]
pub trait DescribesRows<Row>: Table {}

/// The table type `Self` can name a CTE, in
/// [`Select::as_cte`](crate::Select::as_cte) and [`cte`](crate::cte()).
///
/// `#[derive(Table)]` implements it for a struct with `#[table(subquery)]`, and
/// for a table or a view under a [`CteAlias`]. A plain alias of one
/// cannot name a CTE: `from(alias)` would compile, and read every row of the
/// table instead of the CTE.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot name a CTE",
    label = "expected the table value of a struct with `#[table(subquery)]`, or `table.cte_alias::<Name>()`",
    note = "a table of the database, also under an alias, is read without `cte(..)`",
    note = "a write has rows to read only with `returning`"
)]
pub trait CteTable: Table {}

/// The alias `Self` of a table type leaves it a table of the database, a
/// [`ReadableTable`](crate::ReadableTable): `()` for the table itself, or an
/// [`Alias`], but not a [`CteAlias`].
#[diagnostic::on_unimplemented(
    message = "`{Self}` names a CTE, not a table of the database",
    note = "read the CTE with `cte(table)`"
)]
pub trait StoredAlias: TableAlias {}

impl StoredAlias for () {}

// Without this, rustc reports the missing `Alias` instead of the message above.
#[diagnostic::do_not_recommend]
impl<A: Alias> StoredAlias for A {}

/// The alias `Self` of a table type can name whole rows of the table that a
/// query returns: an [`Alias`] for a subquery, or a [`CteAlias`] for a CTE. The
/// table itself, `()`, cannot.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not an alias: the table needs one here, from `table.alias::<Name>()`, or `table.cte_alias::<Name>()` for a CTE",
    note = "`Name` is a type of your own that implements `mizzle::Alias`"
)]
pub trait RowsAlias: TableAlias {}

// Without this, rustc reports the missing `Alias` instead of the message above.
#[diagnostic::do_not_recommend]
impl<A: Alias> RowsAlias for A {}

impl<A: Alias> RowsAlias for CteAlias<A> {}
