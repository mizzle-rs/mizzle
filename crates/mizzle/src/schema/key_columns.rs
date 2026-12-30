//! [`KeyColumns`]: the columns of a unique constraint or of a foreign key.

use crate::Column;

/// A column of the table `T`, or a tuple of 1 to 12 of them, as
/// [`TableDefinition::unique`](crate::TableDefinition::unique) and
/// [`TableDefinition::foreign_key`](crate::TableDefinition::foreign_key) take
/// them. User code does not need to name it.
///
/// `V` is the tuple of the columns' types, also for one column. It is inferred.
///
/// ```
/// use mizzle::{KeyColumns, Table};
///
/// #[derive(Table)]
/// #[table(name = "memberships")]
/// struct Membership {
///     group_id: i64,
///     user_id: i64,
/// }
///
/// fn names<V>(columns: impl KeyColumns<MembershipTable, V>) -> Vec<&'static str> {
///     columns.column_names()
/// }
///
/// assert_eq!(names(memberships.user_id), ["user_id"]);
/// assert_eq!(names((memberships.group_id, memberships.user_id)), ["group_id", "user_id"]);
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a column of `{T}`, or a tuple of its columns",
    label = "expected a column of `{T}`, or a tuple of 1 to 12 of them"
)]
pub trait KeyColumns<T, V> {
    /// The SQL names of the columns, in the order of the key.
    fn column_names(&self) -> Vec<&'static str>;
}

impl<T, V, K> KeyColumns<T, (V,)> for Column<T, V, K> {
    fn column_names(&self) -> Vec<&'static str> {
        vec![self.name()]
    }
}

// `KeyColumns` for tuples of 1 to 12 columns. Each element is
// `index Value Kind`.
macro_rules! tuple_key_columns {
    ($($index:tt $value:ident $kind:ident),+) => {
        impl<T, $($value, $kind),+> KeyColumns<T, ($($value,)+)> for ($(Column<T, $value, $kind>,)+) {
            fn column_names(&self) -> Vec<&'static str> {
                vec![$(self.$index.name()),+]
            }
        }
    };
}

tuple_key_columns!(0 V0 K0);
tuple_key_columns!(0 V0 K0, 1 V1 K1);
tuple_key_columns!(0 V0 K0, 1 V1 K1, 2 V2 K2);
tuple_key_columns!(0 V0 K0, 1 V1 K1, 2 V2 K2, 3 V3 K3);
tuple_key_columns!(0 V0 K0, 1 V1 K1, 2 V2 K2, 3 V3 K3, 4 V4 K4);
tuple_key_columns!(0 V0 K0, 1 V1 K1, 2 V2 K2, 3 V3 K3, 4 V4 K4, 5 V5 K5);
tuple_key_columns!(0 V0 K0, 1 V1 K1, 2 V2 K2, 3 V3 K3, 4 V4 K4, 5 V5 K5, 6 V6 K6);
tuple_key_columns!(0 V0 K0, 1 V1 K1, 2 V2 K2, 3 V3 K3, 4 V4 K4, 5 V5 K5, 6 V6 K6, 7 V7 K7);
tuple_key_columns!(
    0 V0 K0, 1 V1 K1, 2 V2 K2, 3 V3 K3, 4 V4 K4, 5 V5 K5, 6 V6 K6, 7 V7 K7, 8 V8 K8
);
tuple_key_columns!(
    0 V0 K0, 1 V1 K1, 2 V2 K2, 3 V3 K3, 4 V4 K4, 5 V5 K5, 6 V6 K6, 7 V7 K7, 8 V8 K8, 9 V9 K9
);
tuple_key_columns!(
    0 V0 K0, 1 V1 K1, 2 V2 K2, 3 V3 K3, 4 V4 K4, 5 V5 K5, 6 V6 K6, 7 V7 K7, 8 V8 K8, 9 V9 K9,
    10 V10 K10
);
tuple_key_columns!(
    0 V0 K0, 1 V1 K1, 2 V2 K2, 3 V3 K3, 4 V4 K4, 5 V5 K5, 6 V6 K6, 7 V7 K7, 8 V8 K8, 9 V9 K9,
    10 V10 K10, 11 V11 K11
);
