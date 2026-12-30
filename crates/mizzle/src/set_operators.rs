//! Set operators: [`Select::union`], [`Select::intersect`], [`Select::except`]
//! and their `all` forms, ported from Drizzle's `createSetOperator`
//! (`drizzle-orm/src/pg-core/query-builders/select.ts:606`).
//!
//! The result is a [`Select`] again, so it can run, be named with
//! [`as_`](Select::as_) or stand in a condition like any other. In its type,
//! [`Combined`] takes the place of the column list. That leaves only the
//! clauses that Postgres takes after an operator:
//! [`order_by`](Select::order_by), [`limit`](Select::limit),
//! [`offset`](Select::offset) and further operators.

use core::marker::PhantomData;

use crate::type_rules::{ListInScope, SameOuterTables, SameRows};
use crate::{DatabaseRow, DecodeError, FromSet, Select, SelectRow};

/// What a [`Select`] has in place of its column list after a set operator such
/// as [`union`](Select::union). Each row decodes as a row of the first side
/// does: `R` is the [`SelectRow`] of that side.
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::{Combined, WholeRows};
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
/// }
///
/// let query: Select<UserTable, (), Combined<WholeRows>> =
///     select(()).from(users).union(select(()).from(users));
/// ```
#[derive(Debug, Clone, Copy)]
pub struct Combined<R>(PhantomData<fn() -> R>);

impl<S, R: SelectRow<S>> SelectRow<S> for Combined<R> {
    type Row = R::Row;

    const COLUMN_COUNT: usize = R::COLUMN_COUNT;

    fn decode_row(row: &impl DatabaseRow) -> Result<Self::Row, DecodeError> {
        R::decode_row(row)
    }
}

// The return type `R` is a parameter, because with `C::Combined` there rustc
// hides which table a listed column misses behind "method cannot be called".
impl<S: FromSet, D, C> Select<S, D, C> {
    /// `union`: the rows of this query and of `other`, without duplicates.
    ///
    /// Both sides must return the same types in the same order. When only one
    /// side can be `NULL`, make the other an `Option` too:
    /// `sql!(Option<i32>, "{}", users.id)`.
    ///
    /// Clauses before the operator belong to the first side. After it,
    /// [`order_by`](Self::order_by), [`limit`](Self::limit) and
    /// [`offset`](Self::offset) apply to the combined rows, and a further
    /// operator combines these with one more query. This is also how to write
    /// Drizzle's `union(a, b, c)`: `a.union(b).union(c)`.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     name: String,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "customers")]
    /// struct Customer {
    ///     name: String,
    /// }
    ///
    /// let (sql, _) = select((users.name,))
    ///     .from(users)
    ///     .union(select((customers.name,)).from(customers))
    ///     .order_by(users.name)
    ///     .limit(10)
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"(select "name" from "users") union (select "name" from "customers") order by "name" limit $1"#
    /// );
    /// ```
    ///
    /// The combined rows have the column names of the first side, and Postgres
    /// sorts them only by these names. So a sort key must be a column or a
    /// [name](crate::Aliased) that the first side lists, and its table is left
    /// out. To sort by an expression, or to filter the combined rows, make the
    /// query a [subquery](Self::as_) first.
    ///
    /// The other side can start from [`select`](crate::select()) or from a
    /// database: only the first side's database runs the query. [CTEs](crate::with)
    /// belong to the side that they start. For a CTE that both sides read, put
    /// the combined query in the `from` of a query with that CTE.
    ///
    /// Do not call it in a loop over a long list: each call nests the query one
    /// level deeper, and thousands of levels overflow the stack, which ends the
    /// program. Write one query with [`in_array`](crate::in_array) instead.
    pub fn union<Q, E, B, R, I, J>(self, other: Select<Q, E, B>) -> Select<S, D, R>
    where
        C: ListInScope<S, I, Combined = R>,
        Q: FromSet,
        Q::Outer: SameOuterTables<S::Outer>,
        B: ListInScope<Q, J, Row: SameRows<C::Row>>,
    {
        self.combine(" union ", other.into_clauses())
    }

    /// `union all`: like [`union`](Self::union), but it keeps duplicates. It is
    /// also faster, because Postgres does not look for them.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "sales")]
    /// struct Sale {
    ///     cents: i64,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "refunds")]
    /// struct Refund {
    ///     cents: i64,
    /// }
    ///
    /// let (sql, _) = select((sales.cents,))
    ///     .from(sales)
    ///     .union_all(select((refunds.cents,)).from(refunds))
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"(select "cents" from "sales") union all (select "cents" from "refunds")"#
    /// );
    /// ```
    pub fn union_all<Q, E, B, R, I, J>(self, other: Select<Q, E, B>) -> Select<S, D, R>
    where
        C: ListInScope<S, I, Combined = R>,
        Q: FromSet,
        Q::Outer: SameOuterTables<S::Outer>,
        B: ListInScope<Q, J, Row: SameRows<C::Row>>,
    {
        self.combine(" union all ", other.into_clauses())
    }

    /// `intersect`: the rows that both queries return, without duplicates. The
    /// rules of [`union`](Self::union) apply.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     email: String,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "subscribers")]
    /// struct Subscriber {
    ///     email: String,
    /// }
    ///
    /// let (sql, _) = select((users.email,))
    ///     .from(users)
    ///     .intersect(select((subscribers.email,)).from(subscribers))
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"(select "email" from "users") intersect (select "email" from "subscribers")"#
    /// );
    /// ```
    pub fn intersect<Q, E, B, R, I, J>(self, other: Select<Q, E, B>) -> Select<S, D, R>
    where
        C: ListInScope<S, I, Combined = R>,
        Q: FromSet,
        Q::Outer: SameOuterTables<S::Outer>,
        B: ListInScope<Q, J, Row: SameRows<C::Row>>,
    {
        self.combine(" intersect ", other.into_clauses())
    }

    /// `intersect all`: like [`intersect`](Self::intersect), but a row comes
    /// back as often as both queries return it: twice for three times here and
    /// two times there.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "ordered")]
    /// struct Ordered {
    ///     product_id: i64,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "delivered")]
    /// struct Delivered {
    ///     product_id: i64,
    /// }
    ///
    /// let (sql, _) = select((ordered.product_id,))
    ///     .from(ordered)
    ///     .intersect_all(select((delivered.product_id,)).from(delivered))
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"(select "product_id" from "ordered") intersect all (select "product_id" from "delivered")"#
    /// );
    /// ```
    pub fn intersect_all<Q, E, B, R, I, J>(self, other: Select<Q, E, B>) -> Select<S, D, R>
    where
        C: ListInScope<S, I, Combined = R>,
        Q: FromSet,
        Q::Outer: SameOuterTables<S::Outer>,
        B: ListInScope<Q, J, Row: SameRows<C::Row>>,
    {
        self.combine(" intersect all ", other.into_clauses())
    }

    /// `except`: the rows of this query that `other` does not return, without
    /// duplicates. The rules of [`union`](Self::union) apply.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     email: String,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "subscribers")]
    /// struct Subscriber {
    ///     email: String,
    /// }
    ///
    /// let (sql, _) = select((users.email,))
    ///     .from(users)
    ///     .except(select((subscribers.email,)).from(subscribers))
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"(select "email" from "users") except (select "email" from "subscribers")"#
    /// );
    /// ```
    pub fn except<Q, E, B, R, I, J>(self, other: Select<Q, E, B>) -> Select<S, D, R>
    where
        C: ListInScope<S, I, Combined = R>,
        Q: FromSet,
        Q::Outer: SameOuterTables<S::Outer>,
        B: ListInScope<Q, J, Row: SameRows<C::Row>>,
    {
        self.combine(" except ", other.into_clauses())
    }

    /// `except all`: like [`except`](Self::except), but each row of `other`
    /// takes away only one equal row: one of three is left when `other`
    /// returns it twice.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "ordered")]
    /// struct Ordered {
    ///     product_id: i64,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "delivered")]
    /// struct Delivered {
    ///     product_id: i64,
    /// }
    ///
    /// let (sql, _) = select((ordered.product_id,))
    ///     .from(ordered)
    ///     .except_all(select((delivered.product_id,)).from(delivered))
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"(select "product_id" from "ordered") except all (select "product_id" from "delivered")"#
    /// );
    /// ```
    pub fn except_all<Q, E, B, R, I, J>(self, other: Select<Q, E, B>) -> Select<S, D, R>
    where
        C: ListInScope<S, I, Combined = R>,
        Q: FromSet,
        Q::Outer: SameOuterTables<S::Outer>,
        B: ListInScope<Q, J, Row: SameRows<C::Row>>,
    {
        self.combine(" except all ", other.into_clauses())
    }
}
