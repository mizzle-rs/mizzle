//! The sort keys of `order_by`: [`asc`] and [`desc`], ported from Drizzle's
//! `sql/expressions/select.ts`, [`SortOperand`], what these two take, and
//! [`SortKeys`], one key or several.

use core::marker::PhantomData;

use crate::type_rules::{ColumnOrExpr, InScope, Nested};
use crate::{Column, Expr, Sql, Table};

/// A sort key with its direction, in a query whose FROM set is `S`: what
/// [`asc`] and [`desc`] return. A `Vec` of them is a list of sort keys built
/// at run time (see [`SortKeys`]).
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
/// fn by_id(newest_first: bool) -> OrderBy<UserTable> {
///     if newest_first { desc(users.id) } else { asc(users.id) }
/// }
///
/// let (sql, _) = select(()).from(users).order_by(by_id(true)).to_sql();
/// assert_eq!(sql, r#"select "id" from "users" order by "users"."id" desc"#);
/// ```
#[derive(Debug, Clone)]
#[must_use = "a sort key does nothing until it is passed to `order_by`"]
pub struct OrderBy<S> {
    /// What to sort by, without its direction.
    pub(crate) key: Sql,
    pub(crate) descending: bool,
    /// `None` leaves the place of nulls to Postgres: last in ascending order,
    /// first in descending order.
    pub(crate) nulls_first: Option<bool>,
    scope: PhantomData<fn() -> S>,
}

impl<S> OrderBy<S> {
    fn new<V, I>(key: impl SortOperand<V, S, I>, descending: bool) -> Self {
        Self {
            key: key.into_key(),
            descending,
            nulls_first: None,
            scope: PhantomData,
        }
    }

    /// Puts the rows whose key is `NULL` before the others, as [`desc`] does
    /// without this.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     name: Option<String>,
    /// }
    ///
    /// let (sql, _) = select(()).from(users).order_by(asc(users.name).nulls_first()).to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"select "name" from "users" order by "users"."name" asc nulls first"#
    /// );
    /// ```
    pub fn nulls_first(mut self) -> Self {
        self.nulls_first = Some(true);
        self
    }

    /// Puts the rows whose key is `NULL` after the others, as [`asc`] does
    /// without this.
    ///
    /// Postgres uses an [index](crate::Index) for an `order by` only when both
    /// say the same about nulls, even for a column without any.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     name: Option<String>,
    /// }
    ///
    /// let (sql, _) = select(()).from(users).order_by(desc(users.name).nulls_last()).to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"select "name" from "users" order by "users"."name" desc nulls last"#
    /// );
    /// ```
    pub fn nulls_last(mut self) -> Self {
        self.nulls_first = Some(false);
        self
    }

    /// The key with its direction, or an empty `Sql` for an empty key.
    fn into_sql(self) -> Sql {
        let mut sql = self.key;
        if sql.is_empty() {
            return sql;
        }
        sql.push_text(if self.descending { " desc" } else { " asc" });
        match self.nulls_first {
            Some(true) => sql.push_text(" nulls first"),
            Some(false) => sql.push_text(" nulls last"),
            None => {}
        }
        sql
    }
}

/// `key asc`: sort ascending by a column, a [`sql!`](crate::sql!) expression,
/// or the name of a selected one ([`Aliased`](crate::Aliased)).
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
/// let (sql, _) = select(()).from(users).order_by(asc(users.name)).to_sql();
/// assert_eq!(sql, r#"select "name" from "users" order by "users"."name" asc"#);
/// ```
pub fn asc<V, S, I>(key: impl SortOperand<V, S, I>) -> OrderBy<S> {
    OrderBy::new(key, false)
}

/// `key desc`: sort descending by a column, a [`sql!`](crate::sql!)
/// expression, or the name of a selected one ([`Aliased`](crate::Aliased)).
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
/// let (sql, _) = select(()).from(users).order_by(desc(users.name)).to_sql();
/// assert_eq!(sql, r#"select "name" from "users" order by "users"."name" desc"#);
///
/// let longest_first = desc(sql!(i32, "length({})", users.name));
/// let (sql, _) = select(()).from(users).order_by(longest_first).to_sql();
/// assert_eq!(
///     sql,
///     r#"select "name" from "users" order by length("users"."name") desc"#
/// );
/// ```
pub fn desc<V, S, I>(key: impl SortOperand<V, S, I>) -> OrderBy<S> {
    OrderBy::new(key, true)
}

/// What [`asc`] and [`desc`] take, in a query whose FROM set is `S`: a column
/// or an [`Expr`] of type `V`, or one with a name
/// ([`Aliased`](crate::Aliased)).
///
/// `I` is the column's [`InScope`] position, or [`Nested`] for an [`Expr`].
/// It is inferred, user code never names it.
///
/// ```
/// use mizzle::SortOperand;
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
/// }
///
/// fn sorted<V, I>(key: impl SortOperand<V, UserTable, I>, newest_first: bool) -> OrderBy<UserTable> {
///     if newest_first { desc(key) } else { asc(key) }
/// }
///
/// sorted(users.id, true);
/// sorted(sql!(String, "lower({})", users.name), false);
/// sorted(users.name.as_("user_name"), false);
/// ```
#[diagnostic::on_unimplemented(
    message = "cannot sort by `{Self}`",
    label = "expected a column, a `sql!` expression, or the name of one"
)]
pub trait SortOperand<V, S, I> {
    /// The SQL to sort by, without a direction. An empty expression gives an
    /// empty `Sql`.
    fn into_key(self) -> Sql;
}

impl<T: Table + InScope<S, I>, V, K, S, I> SortOperand<V, S, I> for Column<T, V, K> {
    fn into_key(self) -> Sql {
        self.into_sql()
    }
}

impl<V, S> SortOperand<V, S, Nested> for Expr<V, S> {
    fn into_key(self) -> Sql {
        ColumnOrExpr::into_sql(self)
    }
}

/// What [`Select::order_by`](crate::Select::order_by) sorts by, in a query
/// whose FROM set is `S`:
///
/// - a column, in Postgres's default (ascending) order.
/// - an [`Expr`], such as a [`sql!`](crate::sql!) or a condition. Nothing
///   else gives the type of a `sql!` here, so name it:
///   `sql!(String, "lower({})", users.name)`.
/// - a named column or expression that the query selects
///   ([`Aliased`](crate::Aliased)).
/// - [`asc`] or [`desc`] of any of these.
/// - a tuple of 1 to 8 of these: rows that are equal in the first key are
///   sorted by the second, and so on.
/// - a `Vec<OrderBy<S>>`, for keys chosen at run time. An empty one adds no
///   key, and a query without keys has no `order by`.
///
/// A tuple also takes a `Vec` or another tuple in any place, and its keys
/// join the others in order. An empty expression, such as
/// [`and`](crate::and) of no conditions, adds no key.
///
/// `I` is the column's [`InScope`] position, [`Nested`] for [`Expr`] and
/// [`OrderBy`], or the tuple of the keys' markers. It is inferred, user code
/// never names it.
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
/// // The caller's order, with the id last so that pages do not overlap.
/// fn page(sort: Vec<OrderBy<UserTable>>) -> String {
///     select(()).from(users).order_by((sort, users.id)).limit(10).to_sql().0
/// }
///
/// assert_eq!(
///     page(vec![desc(users.name)]),
///     r#"select "id", "name" from "users" order by "users"."name" desc, "users"."id" limit $1"#
/// );
/// assert_eq!(
///     page(vec![]),
///     r#"select "id", "name" from "users" order by "users"."id" limit $1"#
/// );
/// ```
#[diagnostic::on_unimplemented(
    message = "cannot sort by `{Self}`",
    label = "expected a column, a `sql!` expression, `asc(..)`, `desc(..)`, or a tuple or `Vec` of these"
)]
pub trait SortKeys<S, I> {
    /// Appends the keys to `list`, separated by `, ` from each other and
    /// from the keys already in it.
    fn append_to(self, list: &mut Sql);
}

impl<T: Table + InScope<S, I>, V, K, S, I> SortKeys<S, I> for Column<T, V, K> {
    fn append_to(self, list: &mut Sql) {
        list.append_list_item(self.into_sql());
    }
}

impl<V, S> SortKeys<S, Nested> for Expr<V, S> {
    fn append_to(self, list: &mut Sql) {
        list.append_list_item(ColumnOrExpr::into_sql(self));
    }
}

impl<S> SortKeys<S, Nested> for OrderBy<S> {
    fn append_to(self, list: &mut Sql) {
        list.append_list_item(self.into_sql());
    }
}

impl<S> SortKeys<S, Nested> for Vec<OrderBy<S>> {
    fn append_to(self, list: &mut Sql) {
        for key in self {
            key.append_to(list);
        }
    }
}

// `SortKeys` for tuples of 1 to 8 keys. Each element is `index Key Marker`.
macro_rules! tuple_sort_keys {
    ($($index:tt $key:ident $marker:ident),+) => {
        impl<S, $($key, $marker),+> SortKeys<S, ($($marker,)+)> for ($($key,)+)
        where
            $($key: SortKeys<S, $marker>,)+
        {
            fn append_to(self, list: &mut Sql) {
                $(self.$index.append_to(list);)+
            }
        }
    };
}

tuple_sort_keys!(0 K0 I0);
tuple_sort_keys!(0 K0 I0, 1 K1 I1);
tuple_sort_keys!(0 K0 I0, 1 K1 I1, 2 K2 I2);
tuple_sort_keys!(0 K0 I0, 1 K1 I1, 2 K2 I2, 3 K3 I3);
tuple_sort_keys!(0 K0 I0, 1 K1 I1, 2 K2 I2, 3 K3 I3, 4 K4 I4);
tuple_sort_keys!(0 K0 I0, 1 K1 I1, 2 K2 I2, 3 K3 I3, 4 K4 I4, 5 K5 I5);
tuple_sort_keys!(0 K0 I0, 1 K1 I1, 2 K2 I2, 3 K3 I3, 4 K4 I4, 5 K5 I5, 6 K6 I6);
tuple_sort_keys!(0 K0 I0, 1 K1 I1, 2 K2 I2, 3 K3 I3, 4 K4 I4, 5 K5 I5, 6 K6 I6, 7 K7 I7);
