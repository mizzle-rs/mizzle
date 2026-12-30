//! [`GroupKeys`]: the keys of [`Select::group_by`](crate::Select::group_by)
//! and [`Select::distinct_on`](crate::Select::distinct_on).

use crate::type_rules::{ColumnOrExpr, InScope, Nested};
use crate::{Column, Expr, Sql, Table};

/// The keys of [`Select::group_by`](crate::Select::group_by) and
/// [`Select::distinct_on`](crate::Select::distinct_on), in a query whose FROM
/// set is `S`: a column, an [`Expr`] such as a [`sql!`](crate::sql!) that
/// names its type, or a tuple of 1 to 8 of these.
///
/// An empty expression, such as [`and`](crate::and) of no conditions, adds
/// no key. `I` is the column's [`InScope`] position, [`Nested`] for an
/// [`Expr`], or the tuple of the keys' markers. It is inferred, user code
/// never names it.
///
/// ```
/// use mizzle::GroupKeys;
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "orders")]
/// struct Order {
///     status: String,
///     customer_id: i64,
/// }
///
/// fn orders_per<I>(keys: impl GroupKeys<OrderTable, I>) -> String {
///     select((count(),)).from(orders).group_by(keys).to_sql().0
/// }
///
/// assert_eq!(
///     orders_per(orders.status),
///     r#"select count(*) from "orders" group by "orders"."status""#
/// );
/// assert_eq!(
///     orders_per((orders.customer_id, sql!(String, "lower({})", orders.status))),
///     r#"select count(*) from "orders" group by "orders"."customer_id", lower("orders"."status")"#
/// );
/// ```
#[diagnostic::on_unimplemented(
    message = "cannot use `{Self}` as a key of `group_by` or `distinct_on`",
    label = "expected a column, a `sql!` expression, or a tuple of these"
)]
pub trait GroupKeys<S, I> {
    /// Appends the keys to `list`, separated by `, ` from each other and
    /// from the keys already in it.
    fn append_to(self, list: &mut Sql);
}

impl<T: Table + InScope<S, I>, V, K, S, I> GroupKeys<S, I> for Column<T, V, K> {
    fn append_to(self, list: &mut Sql) {
        list.append_list_item(self.into_sql());
    }
}

impl<V, S> GroupKeys<S, Nested> for Expr<V, S> {
    fn append_to(self, list: &mut Sql) {
        list.append_list_item(ColumnOrExpr::into_sql(self));
    }
}

// `GroupKeys` for tuples of 1 to 8 keys. Each element is `index Key Marker`.
macro_rules! tuple_group_keys {
    ($($index:tt $key:ident $marker:ident),+) => {
        impl<S, $($key, $marker),+> GroupKeys<S, ($($marker,)+)> for ($($key,)+)
        where
            $($key: GroupKeys<S, $marker>,)+
        {
            fn append_to(self, list: &mut Sql) {
                $(self.$index.append_to(list);)+
            }
        }
    };
}

tuple_group_keys!(0 K0 I0);
tuple_group_keys!(0 K0 I0, 1 K1 I1);
tuple_group_keys!(0 K0 I0, 1 K1 I1, 2 K2 I2);
tuple_group_keys!(0 K0 I0, 1 K1 I1, 2 K2 I2, 3 K3 I3);
tuple_group_keys!(0 K0 I0, 1 K1 I1, 2 K2 I2, 3 K3 I3, 4 K4 I4);
tuple_group_keys!(0 K0 I0, 1 K1 I1, 2 K2 I2, 3 K3 I3, 4 K4 I4, 5 K5 I5);
tuple_group_keys!(0 K0 I0, 1 K1 I1, 2 K2 I2, 3 K3 I3, 4 K4 I4, 5 K5 I5, 6 K6 I6);
tuple_group_keys!(0 K0 I0, 1 K1 I1, 2 K2 I2, 3 K3 I3, 4 K4 I4, 5 K5 I5, 6 K6 I6, 7 K7 I7);
