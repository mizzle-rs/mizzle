//! [`Select::correlated_with`]: a subquery that uses columns of the query
//! around it.
//!
//! In Drizzle a subquery can use any column, and Postgres finds out which
//! table it means. That goes wrong without an error when the subquery reads a
//! table of the same name: `"users"."id"` is then the inner table's column. So
//! a subquery here says which outer tables it uses, and that is where the
//! names are checked.
//!
//! The query that takes the subquery then checks that it has those tables, with
//! the rule [`OuterTables`](crate::type_rules::OuterTables).

use core::marker::PhantomData;

use crate::table_info::check_outer_names_are_free;
use crate::type_rules::OneSelect;
use crate::{DatabaseRow, DecodeError, FromSet, Select, Table, TableInfo};

impl<S: FromSet, D, C> Select<S, D, C> {
    /// Lets this subquery use the columns of `table`, a table of the query
    /// around it. Call it again for each further table.
    ///
    /// Call it after the joins, and before the clauses that use the columns.
    /// The result only works as a subquery: in a condition such as
    /// [`exists`](crate::exists), [`in_array`](crate::in_array) or a
    /// comparison, as one value ([`as_value`](Select::as_value)), or in a
    /// lateral join ([`left_join_lateral`](Select::left_join_lateral)). It
    /// cannot run on its own, and the query that takes it must have `table` in
    /// its FROM clause.
    ///
    /// In the subquery's own list, a column of `table` reads as an `Option`,
    /// because an outer join of the query around it can leave `table` without a
    /// row. Where that cannot happen, name the type:
    /// `sql!(String, "{}", users.name)`.
    ///
    /// The build fails (`cargo build`, not `cargo check`) when the subquery
    /// reads a table of the same name, because Postgres would then take the
    /// columns from that one. Give one of the two an [alias](crate::Alias):
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     email: String,
    /// }
    ///
    /// struct Other;
    ///
    /// impl Alias for Other {
    ///     const NAME: &'static str = "other";
    /// }
    ///
    /// let other = users.alias::<Other>();
    /// let same_email = select((other.id,))
    ///     .from(other)
    ///     .correlated_with(users)
    ///     .where_(and([eq(other.email, users.email), ne(other.id, users.id)]));
    /// let (sql, _) = select(()).from(users).where_(exists(same_email)).to_sql();
    /// assert!(sql.ends_with(
    ///     r#" where exists (select "other"."id" from "users" "other" where (("other"."email" = "users"."email") and ("other"."id" <> "users"."id")))"#
    /// ));
    /// ```
    pub fn correlated_with<O: Table>(self, _table: O) -> Select<Correlated<S, O>, (), C>
    where
        C: OneSelect,
    {
        const { check_outer_names_are_free::<S, O>() };
        Select::from_clauses((), self.into_clauses())
    }
}

/// The FROM set of a subquery over `S` that also uses columns of `O`, a table
/// of the query around it. [`Select::correlated_with`] gives it. In the condition
/// of [`Select::with_many`], `O` is the whole FROM set of that query.
///
/// ```
/// use mizzle::Correlated;
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
/// }
///
/// #[derive(Table)]
/// #[table(name = "orders")]
/// struct Order {
///     user_id: i32,
/// }
///
/// let subquery: Select<Correlated<OrderTable, UserTable>> =
///     select(()).from(orders).correlated_with(users);
/// ```
#[derive(Debug, Clone, Copy)]
pub struct Correlated<S, O>(PhantomData<fn() -> (S, O)>);

impl<S: FromSet, O: Table> FromSet for Correlated<S, O> {
    type Row = S::Row;

    const TABLES: &'static [TableInfo] = S::TABLES;

    type Outer = (O, S::Outer);

    fn decode_row(row: &impl DatabaseRow) -> Result<Self::Row, DecodeError> {
        S::decode_row(row)
    }
}
