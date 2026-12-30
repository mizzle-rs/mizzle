//! [`FieldTypes`]: the types in one row, for the rule that the query of a
//! [`View`](crate::View) returns what the struct of the view has.

/// A row of the type `Self` has fields of the types `Types`, a tuple in field order.
///
/// `#[derive(Table)]` implements it for its struct, and the tuple that a
/// [column list](crate::ColumnList) reads has its own types. So the rows of a query and the
/// struct of a view can be compared, also when both are structs.
///
/// ```
/// use mizzle::Table;
/// use mizzle::type_rules::FieldTypes;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
/// }
///
/// fn has_types<Row: FieldTypes<Types>, Types>() {}
/// has_types::<User, (i32, String)>();
/// has_types::<(i32, String), (i32, String)>();
/// ```
#[diagnostic::on_unimplemented(
    message = "the query of this view returns `{Self}`, and the struct of the view has the fields `{Types}`",
    label = "the query must return the types of the struct's fields, in field order"
)]
pub trait FieldTypes<Types> {}

macro_rules! field_types_of_tuple {
    ($($field:ident),+) => {
        impl<$($field),+> FieldTypes<($($field,)+)> for ($($field,)+) {}
    };
}

field_types_of_tuple!(A);
field_types_of_tuple!(A, B);
field_types_of_tuple!(A, B, C);
field_types_of_tuple!(A, B, C, D);
field_types_of_tuple!(A, B, C, D, E);
field_types_of_tuple!(A, B, C, D, E, F);
field_types_of_tuple!(A, B, C, D, E, F, G);
field_types_of_tuple!(A, B, C, D, E, F, G, H);
field_types_of_tuple!(A, B, C, D, E, F, G, H, I);
field_types_of_tuple!(A, B, C, D, E, F, G, H, I, J);
field_types_of_tuple!(A, B, C, D, E, F, G, H, I, J, K);
field_types_of_tuple!(A, B, C, D, E, F, G, H, I, J, K, L);
field_types_of_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M);
field_types_of_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M, N);
field_types_of_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M, N, O);
field_types_of_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P);
