//! `select distinct` and `distinct on`: [`select_distinct`] and
//! [`Select::distinct_on`], ported from Drizzle's `selectDistinct` and
//! `selectDistinctOn` (`drizzle-orm/src/pg-core/db.ts:185`).

use crate::sql::SqlWriter;
use crate::type_rules::OneSelect;
use crate::{ColumnList, FromSet, GroupKeys, Select, SelectBuilder, Sql};

/// Which rows a select drops as duplicates.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) enum Distinct {
    /// None.
    #[default]
    No,
    /// `distinct`: rows equal in every selected value.
    Rows,
    /// `distinct on (..)`: rows equal in these keys, separated by `, `.
    On(Sql),
}

impl Distinct {
    /// The keys of `distinct on`.
    pub(crate) fn keys(&self) -> Option<&Sql> {
        match self {
            Self::On(keys) => Some(keys),
            Self::No | Self::Rows => None,
        }
    }

    /// Appends `distinct ` or `distinct on (..) `, or nothing.
    pub(crate) fn write_sql<'a>(&'a self, writer: &mut SqlWriter<'a>) {
        match self {
            Self::No => {}
            Self::Rows => writer.push_str("distinct "),
            Self::On(keys) => {
                writer.push_str("distinct on (");
                writer.push_sql(keys);
                writer.push_str(") ");
            }
        }
    }
}

/// Starts a `select distinct` that is only rendered, never run: of the rows
/// that are equal in every selected value, it returns one.
///
/// `columns` is a [`ColumnList`], as for [`select`](crate::select()). To run the
/// query, start it from a database instead, with
/// [`Session::select_distinct`](crate::Session::select_distinct).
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
/// let (sql, _) = select_distinct((users.name,)).from(users).to_sql();
/// assert_eq!(sql, r#"select distinct "name" from "users""#);
/// ```
pub fn select_distinct<C: ColumnList>(columns: C) -> SelectBuilder<(), C> {
    SelectBuilder::new((), columns).distinct()
}

impl<S: FromSet, D, C> Select<S, D, C> {
    /// Keeps one row of all the rows that are equal in the keys: a column, a
    /// [`sql!`](crate::sql!) expression, or a tuple of these (see
    /// [`GroupKeys`]). Unlike [`group_by`](Self::group_by) it returns whole
    /// rows, not values of a group.
    ///
    /// The row it keeps is the first in the order of
    /// [`order_by`](Self::order_by), and an arbitrary one without it. Sort by
    /// the keys first, then by what picks the row. Postgres rejects a query
    /// that sorts by anything else first, or whose key contains a parameter
    /// and is repeated in `order_by`: `$1` and `$2` never count as equal.
    ///
    /// This is Drizzle's `db.selectDistinctOn([keys])`, but it comes after
    /// `from`, and after the join of any table that a key names. A second
    /// call replaces every key of the first, and `distinct_on` replaces the
    /// `distinct` of [`select_distinct`].
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "orders")]
    /// struct Order {
    ///     id: i64,
    ///     customer_id: i64,
    /// }
    ///
    /// let newest_of_each_customer = select(())
    ///     .from(orders)
    ///     .distinct_on(orders.customer_id)
    ///     .order_by((orders.customer_id, desc(orders.id)));
    /// assert_eq!(
    ///     newest_of_each_customer.to_sql().0,
    ///     r#"select distinct on ("orders"."customer_id") "id", "customer_id" from "orders" order by "orders"."customer_id", "orders"."id" desc"#
    /// );
    /// ```
    pub fn distinct_on<I>(self, keys: impl GroupKeys<S, I>) -> Self
    where
        C: OneSelect,
    {
        let mut list = Sql::default();
        keys.append_to(&mut list);
        self.with_distinct(Distinct::On(list))
    }
}
