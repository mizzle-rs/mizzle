//! Derive macros for mizzle. Use them through the `mizzle` crate,
//! which documents them with examples.

mod identity;
mod placeholders;
mod table;
mod table_definition;
mod value;

use proc_macro::TokenStream;
use quote::{ToTokens, quote};
use syn::{DeriveInput, parse_macro_input};

/// Derives `mizzle::Table`: a table type, its `Table` impl and a table
/// value with one typed column per field. The attributes and an example are
/// documented on the `mizzle::Table` re-export.
#[proc_macro_derive(Table, attributes(table, column))]
pub fn derive_table(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    table::expand(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Derives `mizzle::Placeholders`: a struct with a placeholder for each field,
/// for a prepared query. Documented on the `mizzle::Placeholders` re-export.
#[proc_macro_derive(Placeholders)]
pub fn derive_placeholders(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    placeholders::expand(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Derives `mizzle::IntoValue` for a newtype or an enum stored as its
/// label. Documented on the `mizzle::IntoValue` re-export.
#[proc_macro_derive(IntoValue, attributes(mizzle, pg_enum))]
pub fn derive_into_value(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    value::expand_into_value(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Derives `mizzle::FromValue` for a newtype or an enum stored as its
/// label. Documented on the `mizzle::FromValue` re-export.
#[proc_macro_derive(FromValue, attributes(mizzle, pg_enum))]
pub fn derive_from_value(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    value::expand_from_value(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// `value` as an `Option` of the generated code.
fn option(value: Option<&impl ToTokens>) -> proc_macro2::TokenStream {
    match value {
        Some(value) => quote!(::core::option::Option::Some(#value)),
        None => quote!(::core::option::Option::None),
    }
}
