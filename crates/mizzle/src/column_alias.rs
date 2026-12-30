//! [`Aliased`]: a selected column or expression with a name, Drizzle's
//! `.as('name')` (`SQL.Aliased` in `drizzle-orm/src/sql/sql.ts:978`).
//!
//! In a column list it renders as `<field> as "name"`, and in `order_by` as
//! `"name"`. Nothing else takes it: Postgres does not know the names of the
//! list in `where` and `having`, and reads a name in `group by` as a column
//! of the table first, which groups by the wrong values without an error.
//! For names of whole tables, see `alias.rs`.

use crate::order_by::{SortKeys, SortOperand};
use crate::type_rules::{ColumnOrExpr, GroupField, InScope, Nested};
use crate::{Column, Expr, ListedField, SelectedField, Sql, Table};

/// A column or an [`Expr`] with a name, for the [column
/// list](crate::ColumnList) of a select. [`Column::as_`] and
/// [`Expr::as_`] return it.
///
/// Use the same value in [`order_by`](crate::Select::order_by), [`asc`] and
/// [`desc`] to sort by the selected value, without writing an expression
/// twice. It reads as the same type as without the name.
///
/// List it in `select(..)` too when you sort by it. Postgres rejects a name that
/// is not in the list, unless a column of the table has that name: then it
/// sorts by that column.
///
/// Conditions, aggregates, [`group_by`](crate::Select::group_by) and
/// [`distinct_on`](crate::Select::distinct_on) do not take it. Use the column
/// or the expression itself there.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
/// }
///
/// let name_length = sql!(i32, "length({})", users.name).as_("name_length");
/// let query = select((users.id, name_length.clone()))
///     .from(users)
///     .order_by(desc(name_length));
/// assert_eq!(
///     query.to_sql().0,
///     r#"select "id", length("name") as "name_length" from "users" order by "name_length" desc"#
/// );
/// ```
///
/// [`asc`]: crate::asc
/// [`desc`]: crate::desc
#[derive(Debug, Clone, Copy)]
#[must_use = "a named column does nothing until it is used in a query"]
pub struct Aliased<F> {
    field: F,
    name: &'static str,
}

impl<T, V, K> Column<T, V, K> {
    /// Names the column in the result, `"amount" as "total"`, to sort by the
    /// name or to tell two columns of the same name apart. See [`Aliased`].
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "orders")]
    /// struct Order {
    ///     amount: i64,
    /// }
    ///
    /// let total = orders.amount.as_("total");
    /// let (sql, _) = select((total,)).from(orders).order_by(total).to_sql();
    /// assert_eq!(sql, r#"select "amount" as "total" from "orders" order by "total""#);
    /// ```
    pub const fn as_(self, name: &'static str) -> Aliased<Self> {
        Aliased { field: self, name }
    }
}

impl<V, S> Expr<V, S> {
    /// Names the expression in the result, `count(*) as "total"`, to sort by
    /// it without writing it twice. See [`Aliased`].
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "orders")]
    /// struct Order {
    ///     status: String,
    /// }
    ///
    /// let total = count().as_("total");
    /// let (sql, _) = select((orders.status, total.clone()))
    ///     .from(orders)
    ///     .group_by(orders.status)
    ///     .order_by(desc(total))
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"select "status", count(*) as "total" from "orders" group by "orders"."status" order by "total" desc"#
    /// );
    /// ```
    pub const fn as_(self, name: &'static str) -> Aliased<Self> {
        Aliased { field: self, name }
    }
}

impl<F: SelectedField<S, I>, S, I> SelectedField<S, I> for Aliased<F> {
    type Value = F::Value;
}

impl<F: ListedField> ListedField for Aliased<F> {
    const HAS_NAME: bool = true;

    fn append_to(self, sql: &mut Sql) {
        self.field.append_to(sql);
        sql.push_field_name(self.name);
    }
}

impl<F: GroupField<S, I>, S, I> GroupField<S, I> for Aliased<F> {
    type Own = F::Own;
    type Table = F::Table;
}

impl<F: ColumnOrExpr<V, S, I>, V, S, I> SortOperand<V, S, I> for Aliased<F> {
    fn into_key(self) -> Sql {
        name_as_key(self.name)
    }
}

// One impl per field type: a single one for `F: ColumnOrExpr<V, S, I>` is
// E0207, because neither `SortKeys` nor `Aliased` names `V`.
impl<T: Table + InScope<S, I>, V, K, S, I> SortKeys<S, I> for Aliased<Column<T, V, K>> {
    fn append_to(self, list: &mut Sql) {
        list.append_list_item(name_as_key(self.name));
    }
}

impl<V, S> SortKeys<S, Nested> for Aliased<Expr<V, S>> {
    fn append_to(self, list: &mut Sql) {
        list.append_list_item(name_as_key(self.name));
    }
}

fn name_as_key(name: &'static str) -> Sql {
    let mut sql = Sql::default();
    sql.push_identifier(name);
    sql
}
