//! What a column compares with: [`Operand`] on the right side of a condition,
//! [`ColumnOrExpr`] on the left. [`SqlArg`] is an argument of
//! [`sql!`](crate::sql!), which has no type to match.

use crate::type_rules::{InScope, ListInScope, OuterTables};
use crate::{
    Column, Combined, Condition, Expr, FromSet, IntoValue, ReadableTable, Select, Sql, Table,
    TableInfo, Value,
};

/// Position marker of [`Operand`]: the operand is a value, sent as a
/// parameter.
#[derive(Debug, Clone, Copy)]
pub struct Param;

/// Position marker of [`Operand`]: the operand is a [`Condition`], rendered
/// in place.
#[derive(Debug, Clone, Copy)]
pub struct Nested;

/// Marker of [`SqlArg`]: the argument is a table, rendered as its name.
#[derive(Debug, Clone, Copy)]
pub struct TableName;

/// A column of type `V` of a table in the FROM set `S`, or an
/// [`Expr<V, S>`](Expr) such as a typed [`sql!`](crate::sql!), a condition or
/// [`count()`](crate::count).
///
/// The left side of a condition ([`eq`](crate::eq)) and the argument of an
/// aggregate ([`max`](crate::max)). Nothing there gives the type of a `sql!`,
/// so name it: `sql!(i32, "length({})", users.name)`.
///
/// `I` is the column's [`InScope`] position, or [`Nested`] for an [`Expr`].
/// It is inferred, user code never names it.
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::type_rules::ColumnOrExpr;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
/// }
///
/// fn different_values<V, I>(operand: impl ColumnOrExpr<V, UserTable, I>) -> String {
///     select((count_distinct(operand),)).from(users).to_sql().0
/// }
///
/// assert_eq!(
///     different_values(users.id),
///     r#"select count(distinct "id") from "users""#
/// );
/// assert_eq!(
///     different_values(sql!(String, "lower({})", users.name)),
///     r#"select count(distinct lower("name")) from "users""#
/// );
/// ```
#[diagnostic::on_unimplemented(
    message = "expected a column or an expression of type `{V}`, found `{Self}`",
    label = "not a column or an expression of this type"
)]
pub trait ColumnOrExpr<V, S, I> {
    /// The column's qualified name, or the expression as is. An empty
    /// expression gives an empty `Sql`.
    fn into_sql(self) -> Sql;
}

impl<T: Table + InScope<S, I>, V, K, S, I> ColumnOrExpr<V, S, I> for Column<T, V, K> {
    fn into_sql(self) -> Sql {
        let mut sql = Sql::default();
        sql.push_column(self);
        sql
    }
}

impl<V, S> ColumnOrExpr<V, S, Nested> for Expr<V, S> {
    fn into_sql(self) -> Sql {
        self.into_sql().unwrap_or_default()
    }
}

/// The SQL of `operand` where the SQL around it needs one, as in
/// `count(..)`: an empty expression renders as `null`.
pub(crate) fn sql_or_null<V, S, I>(operand: impl ColumnOrExpr<V, S, I>) -> Sql {
    let mut sql = operand.into_sql();
    if sql.is_empty() {
        sql.push_text("null");
    }
    sql
}

/// The right side of a comparison with a column or an expression of type `V`,
/// in a query whose FROM set is `S`.
///
/// Implemented for a value of type `V` (it becomes a parameter), for `&str`
/// when `V` is `String`, for a column from a table in `S` holding `V`, or the
/// same type with or without `Option` (a nullable foreign key compares with the
/// key it references), for a [`Select`] that lists one such column (a
/// comparison with a subquery that finds no row is never true), for an
/// [`Expr<V, S>`](Expr) such as a typed [`sql!`](crate::sql!), and for a
/// [`Condition`] when `V` is `Option<bool>` (`eq(t.flag, is_null(t.note))`).
/// `I` is [`Param`] for a value, the column's [`InScope`] position for a
/// column, [`Nested`] for an expression, and the positions of the outer tables
/// that a subquery names. It is inferred, user code never names it. A type of
/// your own implements it with a marker of its own as `I`, as the [`Sql`]
/// example shows.
///
/// A condition without parentheses of its own gets them:
/// `eq(t.flag, eq(t.id, 1))` renders `"t"."flag" = ("t"."id" = $1)`. Drizzle
/// leaves them out, and Postgres then refuses the query or reads it in another
/// order. The text of a [`sql!`](crate::sql!) renders as you write it.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "orders")]
/// struct Order {
///     total_cents: i64,
///     discount_cents: i64,
/// }
///
/// let with_value: Condition<OrderTable> = gt(orders.total_cents, 1000);
/// let with_column: Condition<OrderTable> = gt(orders.total_cents, orders.discount_cents);
/// ```
#[diagnostic::on_unimplemented(
    message = "cannot compare `{V}` with `{Self}`",
    label = "expected a `{V}` value, or a `{V}` column of a table in FROM"
)]
pub trait Operand<V, S, I> {
    /// Appends the operand to `sql`: a parameter for a value, the qualified
    /// name for a column. Conditions call this, user code does not need to.
    fn append_to(self, sql: &mut Sql);
}

impl<V: IntoValue, S> Operand<V, S, Param> for V {
    fn append_to(self, sql: &mut Sql) {
        sql.push_param(self.into_value());
    }
}

// No impl for `&String` or `Option<&str>`: rustc could then not infer the type
// of `name.as_ref()` or `None` (`tests/inferred_value_types.rs`).
impl<S> Operand<String, S, Param> for &str {
    fn append_to(self, sql: &mut Sql) {
        sql.push_param(self.into_value());
    }
}

impl<T: Table + InScope<S, I>, V, K, S, I> Operand<V, S, I> for Column<T, V, K> {
    fn append_to(self, sql: &mut Sql) {
        sql.push_column(self);
    }
}

// Columns compare whatever their nullability, as a nullable foreign key
// with the key it references in a join's `on`.
impl<T: Table + InScope<S, I>, V, K, S, I> Operand<Option<V>, S, I> for Column<T, V, K> {
    fn append_to(self, sql: &mut Sql) {
        sql.push_column(self);
    }
}

impl<T: Table + InScope<S, I>, V, K, S, I> Operand<V, S, I> for Column<T, Option<V>, K> {
    fn append_to(self, sql: &mut Sql) {
        sql.push_column(self);
    }
}

impl<V, S> Operand<V, S, Nested> for Expr<V, S> {
    fn append_to(self, sql: &mut Sql) {
        append_operand_expr(self, sql);
    }
}

impl<S> Operand<Option<bool>, S, Nested> for Condition<S> {
    fn append_to(self, sql: &mut Sql) {
        append_operand_expr(self, sql);
    }
}

impl<Q, D, C, V, S, I, J> Operand<V, S, (I, J)> for Select<Q, D, C>
where
    Q: FromSet,
    Q::Outer: OuterTables<S, I>,
    C: ListInScope<Q, J, Rows: ComparableRows<V>>,
{
    fn append_to(self, sql: &mut Sql) {
        sql.push_subquery(self.into_clauses());
    }
}

/// The rows `Self` of a subquery on the right side of a condition have one
/// column, which compares with a `V`: both hold the same type, and either one
/// can be an `Option` of it.
#[diagnostic::on_unimplemented(
    message = "cannot compare `{V}` with a subquery that returns `{Self}`",
    label = "expected a subquery that lists one `{V}` column",
    note = "a subquery lists its column first: `select((column,)).from(table)`"
)]
pub trait ComparableRows<V> {}

impl<V> ComparableRows<V> for (V,) {}

impl<V> ComparableRows<V> for (Option<V>,) {}

impl<V> ComparableRows<Option<V>> for (V,) {}

impl<V, R: ComparableRows<V>> ComparableRows<V> for Combined<R> {}

/// Appends the expression, in parentheses when it is a condition that needs them.
/// An empty one is a `NULL` parameter, as Drizzle binds `and()`'s `undefined`.
pub(super) fn append_operand_expr<V, S>(expr: Expr<V, S>, sql: &mut Sql) {
    match expr.into_sql() {
        Some(inner) => sql.append(inner.into_operand()),
        None => sql.push_param(Value::Null),
    }
}

/// An argument of [`sql!`](crate::sql!) in a query whose FROM set is `S`.
///
/// Implemented for a value (it becomes a parameter), a column of a table in
/// `S` (it renders qualified), a table (it renders as its name), a
/// [`Subquery`](crate::Subquery) (its query and its name) and an [`Expr`] (it
/// renders in place, nothing when empty). `I` is the marker of [`Operand`]:
/// [`Param`], the column's [`InScope`] position, or [`Nested`], and
/// [`TableName`] for a table. It is inferred, user code never names it.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
/// }
///
/// let at_least: Condition<UserTable> = sql!("{} >= {}", users.id, 10);
/// let (sql, params) = select(()).from(users).where_(at_least).to_sql();
/// assert_eq!(sql, r#"select "id" from "users" where "users"."id" >= $1"#);
/// assert_eq!(params, [Value::I32(10)]);
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be an argument of `sql!`",
    label = "expected a value, a column of a table in FROM, a table, or an `Expr`"
)]
pub trait SqlArg<S, I> {
    /// Appends the argument to `sql`.
    fn append_to(self, sql: &mut Sql);
}

impl<V: IntoValue, S> SqlArg<S, Param> for V {
    fn append_to(self, sql: &mut Sql) {
        sql.push_param(self.into_value());
    }
}

impl<T: Table + InScope<S, I>, V, K, S, I> SqlArg<S, I> for Column<T, V, K> {
    fn append_to(self, sql: &mut Sql) {
        sql.push_column(self);
    }
}

impl<T: ReadableTable, S> SqlArg<S, TableName> for T {
    fn append_to(self, sql: &mut Sql) {
        sql.push_table_name(TableInfo::of::<T>());
    }
}

impl<V, S> SqlArg<S, Nested> for Expr<V, S> {
    fn append_to(self, sql: &mut Sql) {
        if let Some(inner) = self.into_sql() {
            sql.append(inner);
        }
    }
}
