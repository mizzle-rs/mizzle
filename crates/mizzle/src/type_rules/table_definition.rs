//! What belongs to a table in a [schema](crate::Schema): the two forms in which
//! an index or a constraint is given ([`OnlyKeys`], [`WithOptions`]), and which
//! columns a foreign key can reference ([`ReferencesTypes`]).

use core::marker::PhantomData;

/// Marker of [`IntoIndex`](crate::IntoIndex),
/// [`IntoUniqueConstraint`](crate::IntoUniqueConstraint) and
/// [`ForeignKeyTarget`](crate::ForeignKeyTarget): only the keys, such as
/// `orders.status`. `V` is the tuple of the types of the columns, where the trait
/// does not have it.
#[derive(Debug, Clone, Copy)]
pub struct OnlyKeys<V = ()>(PhantomData<fn() -> V>);

/// Marker of the same traits as [`OnlyKeys`]: a value that also has options, such
/// as an [`Index`](crate::Index).
#[derive(Debug, Clone, Copy)]
pub struct WithOptions;

/// Columns of the types `Self`, a tuple, can reference columns of the types `To`:
/// as many, and each pair a [`ReferencesType`].
///
/// ```
/// use mizzle::type_rules::ReferencesTypes;
///
/// fn can_reference<From: ReferencesTypes<To>, To>() {}
/// can_reference::<(i64, Option<String>), (i64, String)>();
/// ```
pub trait ReferencesTypes<To> {}

/// A column of the type `Self` can reference a column of the type `To`: the same
/// type, where either can be an `Option`.
#[diagnostic::on_unimplemented(
    message = "a foreign key column of the type `{Self}` cannot reference a column of the type `{To}`",
    label = "expected a column of the type `{Self}`, or an `Option` of it"
)]
pub trait ReferencesType<To> {}

impl<V> ReferencesType<V> for V {}

impl<V> ReferencesType<V> for Option<V> {}

impl<V> ReferencesType<Option<V>> for V {}

// `ReferencesTypes` for tuples of 1 to 12 columns. Each element is `From To`.
macro_rules! tuple_references_types {
    ($($from:ident $to:ident),+) => {
        impl<$($from: ReferencesType<$to>, $to),+> ReferencesTypes<($($to,)+)> for ($($from,)+) {}
    };
}

tuple_references_types!(F0 T0);
tuple_references_types!(F0 T0, F1 T1);
tuple_references_types!(F0 T0, F1 T1, F2 T2);
tuple_references_types!(F0 T0, F1 T1, F2 T2, F3 T3);
tuple_references_types!(F0 T0, F1 T1, F2 T2, F3 T3, F4 T4);
tuple_references_types!(F0 T0, F1 T1, F2 T2, F3 T3, F4 T4, F5 T5);
tuple_references_types!(F0 T0, F1 T1, F2 T2, F3 T3, F4 T4, F5 T5, F6 T6);
tuple_references_types!(F0 T0, F1 T1, F2 T2, F3 T3, F4 T4, F5 T5, F6 T6, F7 T7);
tuple_references_types!(F0 T0, F1 T1, F2 T2, F3 T3, F4 T4, F5 T5, F6 T6, F7 T7, F8 T8);
tuple_references_types!(F0 T0, F1 T1, F2 T2, F3 T3, F4 T4, F5 T5, F6 T6, F7 T7, F8 T8, F9 T9);
tuple_references_types!(
    F0 T0, F1 T1, F2 T2, F3 T3, F4 T4, F5 T5, F6 T6, F7 T7, F8 T8, F9 T9, F10 T10
);
tuple_references_types!(
    F0 T0, F1 T1, F2 T2, F3 T3, F4 T4, F5 T5, F6 T6, F7 T7, F8 T8, F9 T9, F10 T10, F11 T11
);
