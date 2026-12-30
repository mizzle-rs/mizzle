//! `#[derive(IntoValue)]` and `#[derive(FromValue)]`: how a user's own type
//! is stored in a column. A struct with one field is stored as that field,
//! an enum without fields as the text label of its variant.
//!
//! The local names of the generated code start with `__`, for the reason in `table.rs`.

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::ext::IdentExt;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::token::Comma;
use syn::{Attribute, Data, DeriveInput, Fields, Ident, LitStr, Member, Type, Variant};

use crate::option;

const UNSUPPORTED_TYPE: &str = "`IntoValue` and `FromValue` can be derived for a struct with one \
                                field or an enum whose variants have no fields";

/// The two kinds of type the derives accept.
enum ValueType<'a> {
    Newtype {
        field: Member,
        inner: &'a Type,
    },
    Enum {
        variants: Vec<LabeledVariant<'a>>,
        /// `None` for an enum that is stored as `text`.
        pg_enum: Option<PgEnum>,
    },
}

/// The Postgres enum that `#[pg_enum(schema = "..", name = "..")]` names.
struct PgEnum {
    schema: Option<LitStr>,
    name: LitStr,
}

/// An enum variant and the text it is stored as.
struct LabeledVariant<'a> {
    variant: &'a Ident,
    label: String,
}

pub(crate) fn expand_into_value(input: &DeriveInput) -> syn::Result<TokenStream> {
    let ident = &input.ident;
    let (sql_type, nullable, labels, as_text, body) = match parse_value_type(input)? {
        ValueType::Newtype { field, inner } => {
            // All spanned on the inner type, so an inner type without
            // `IntoValue` is reported at the field.
            let into_value =
                quote_spanned!(inner.span()=> <#inner as ::mizzle::IntoValue>::into_value);
            (
                quote_spanned!(inner.span()=> <#inner as ::mizzle::IntoValue>::SQL_TYPE),
                quote_spanned!(inner.span()=> <#inner as ::mizzle::IntoValue>::NULLABLE),
                quote_spanned!(inner.span()=> <#inner as ::mizzle::IntoValue>::LABELS),
                quote_spanned!(inner.span()=> <#inner as ::mizzle::IntoValue>::as_text(&self.#field)),
                quote!(#into_value(self.#field)),
            )
        }
        ValueType::Enum { variants, pg_enum } => {
            let idents = variants.iter().map(|variant| variant.variant);
            let labels: Vec<&String> = variants.iter().map(|variant| &variant.label).collect();
            let label = quote!(match self { #( Self::#idents => #labels, )* });
            (
                enum_sql_type(pg_enum.as_ref()),
                quote!(false),
                quote!(&[#( #labels ),*]),
                quote!(::core::option::Option::Some(#label)),
                quote!(::mizzle::Value::Text(::std::string::String::from(#label))),
            )
        }
    };
    Ok(quote! {
        impl ::mizzle::IntoValue for #ident {
            const SQL_TYPE: ::core::option::Option<::mizzle::SqlType> = #sql_type;
            const NULLABLE: bool = #nullable;
            const LABELS: &'static [&'static str] = #labels;

            fn as_text(&self) -> ::core::option::Option<&str> {
                #as_text
            }

            fn into_value(self) -> ::mizzle::Value {
                #body
            }
        }
    })
}

/// The Postgres type of a column that stores an enum.
fn enum_sql_type(pg_enum: Option<&PgEnum>) -> TokenStream {
    let Some(PgEnum { schema, name }) = pg_enum else {
        return quote!(::core::option::Option::Some(::mizzle::SqlType::new("text")));
    };
    let schema = option(schema.as_ref());
    quote! {
        ::core::option::Option::Some(::mizzle::SqlType::of_enum(::mizzle::PgEnum {
            schema: #schema,
            name: #name,
            labels: <Self as ::mizzle::IntoValue>::LABELS,
        }))
    }
}

pub(crate) fn expand_from_value(input: &DeriveInput) -> syn::Result<TokenStream> {
    let ident = &input.ident;
    let body = match parse_value_type(input)? {
        ValueType::Newtype { field, inner } => {
            let from_value =
                quote_spanned!(inner.span()=> <#inner as ::mizzle::FromValue>::from_value);
            quote!(#from_value(__value).map(|__inner| Self { #field: __inner }))
        }
        ValueType::Enum { variants, .. } => {
            let idents = variants.iter().map(|variant| variant.variant);
            let labels = variants.iter().map(|variant| &variant.label);
            let unknown_label = format!("`{}` has no label `{{}}`", ident.unraw());
            quote! {
                match __value {
                    #(
                        ::mizzle::ValueRef::Text(#labels) => {
                            ::core::result::Result::Ok(Self::#idents)
                        }
                    )*
                    ::mizzle::ValueRef::Text(__label) => ::core::result::Result::Err(
                        ::mizzle::FromValueError::Invalid(
                            ::std::format!(#unknown_label, __label),
                        ),
                    ),
                    __other => ::core::result::Result::Err(
                        ::mizzle::FromValueError::wrong_type("text", __other),
                    ),
                }
            }
        }
    };
    Ok(quote! {
        impl ::mizzle::FromValue for #ident {
            type Nullable = ::core::option::Option<Self>;

            fn from_value(
                __value: ::mizzle::ValueRef<'_>,
            ) -> ::core::result::Result<Self, ::mizzle::FromValueError> {
                #body
            }
        }
    })
}

fn parse_value_type(input: &DeriveInput) -> syn::Result<ValueType<'_>> {
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "`IntoValue` and `FromValue` cannot be derived for a generic type",
        ));
    }
    refuse_label(&input.attrs)?;
    match &input.data {
        Data::Struct(data) => parse_newtype(input, &data.fields),
        Data::Enum(data) if !data.variants.is_empty() => Ok(ValueType::Enum {
            variants: parse_variants(&data.variants)?,
            pg_enum: PgEnum::parse(&input.attrs)?,
        }),
        _ => Err(syn::Error::new_spanned(&input.ident, UNSUPPORTED_TYPE)),
    }
}

fn parse_newtype<'a>(input: &DeriveInput, fields: &'a Fields) -> syn::Result<ValueType<'a>> {
    let mut members = fields.iter().zip(fields.members());
    let (Some((field, member)), None) = (members.next(), members.next()) else {
        return Err(syn::Error::new_spanned(&input.ident, UNSUPPORTED_TYPE));
    };
    refuse_label(&field.attrs)?;
    refuse_pg_enum(&input.attrs)?;
    refuse_pg_enum(&field.attrs)?;
    Ok(ValueType::Newtype {
        field: member,
        inner: &field.ty,
    })
}

fn parse_variants(variants: &Punctuated<Variant, Comma>) -> syn::Result<Vec<LabeledVariant<'_>>> {
    let mut labeled: Vec<LabeledVariant<'_>> = Vec::new();
    for variant in variants {
        if !matches!(variant.fields, Fields::Unit) {
            return Err(syn::Error::new_spanned(
                variant,
                "a variant stored as its label cannot have fields",
            ));
        }
        refuse_pg_enum(&variant.attrs)?;
        let label = label_attr(&variant.attrs)?.unwrap_or_else(|| default_label(&variant.ident));
        if let Some(other) = labeled.iter().find(|other| other.label == label) {
            return Err(syn::Error::new_spanned(
                variant,
                format!("`{}` already has the label `{label}`", other.variant),
            ));
        }
        labeled.push(LabeledVariant {
            variant: &variant.ident,
            label,
        });
    }
    Ok(labeled)
}

impl PgEnum {
    fn parse(attrs: &[Attribute]) -> syn::Result<Option<Self>> {
        let Some(attr) = attrs.iter().find(|attr| attr.path().is_ident("pg_enum")) else {
            return Ok(None);
        };
        let mut schema = None;
        let mut name = None;
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("schema") {
                schema = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("name") {
                name = Some(meta.value()?.parse()?);
            } else {
                return Err(meta.error("unknown pg_enum attribute, expected `name` or `schema`"));
            }
            Ok(())
        })?;
        match name {
            Some(name) => Ok(Some(Self { schema, name })),
            None => Err(syn::Error::new_spanned(
                attr,
                "a Postgres enum needs a name: #[pg_enum(name = \"..\")]",
            )),
        }
    }
}

/// The label from `#[mizzle(label = "..")]`, if there is one.
fn label_attr(attrs: &[Attribute]) -> syn::Result<Option<String>> {
    let mut label = None;
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("mizzle")) {
        attr.parse_nested_meta(|meta| {
            if !meta.path.is_ident("label") {
                return Err(meta.error("unknown mizzle attribute, expected `label`"));
            }
            label = Some(meta.value()?.parse::<LitStr>()?.value());
            Ok(())
        })?;
    }
    Ok(label)
}

/// An error for `#[mizzle(..)]` where it would do nothing.
fn refuse_label(attrs: &[Attribute]) -> syn::Result<()> {
    match attrs.iter().find(|attr| attr.path().is_ident("mizzle")) {
        Some(attr) => Err(syn::Error::new_spanned(
            attr,
            "#[mizzle(label = \"..\")] belongs on an enum variant",
        )),
        None => Ok(()),
    }
}

/// An error for `#[pg_enum(..)]` where it would do nothing.
fn refuse_pg_enum(attrs: &[Attribute]) -> syn::Result<()> {
    match attrs.iter().find(|attr| attr.path().is_ident("pg_enum")) {
        Some(attr) => Err(syn::Error::new_spanned(
            attr,
            "#[pg_enum(name = \"..\")] belongs on an enum",
        )),
        None => Ok(()),
    }
}

/// The variant's name in snake case, by the same rule as serde's
/// `rename_all = "snake_case"`: an underscore before every capital letter
/// but the first.
fn default_label(variant: &Ident) -> String {
    let mut label = String::new();
    for letter in variant.unraw().to_string().chars() {
        if letter.is_uppercase() && !label.is_empty() {
            label.push('_');
        }
        label.extend(letter.to_lowercase());
    }
    label
}

#[cfg(test)]
mod tests {
    use super::{default_label, expand_from_value, expand_into_value};
    use syn::parse_quote;

    /// Both derives refuse the same types with the same message.
    fn error_of(input: syn::DeriveInput) -> String {
        let into_value = expand_into_value(&input).unwrap_err().to_string();
        let from_value = expand_from_value(&input).unwrap_err().to_string();
        assert_eq!(into_value, from_value);
        into_value
    }

    #[test]
    fn labels_are_snake_case() {
        let cases = [
            (parse_quote!(Placed), "placed"),
            (parse_quote!(InReview), "in_review"),
            (parse_quote!(Level2), "level2"),
            (parse_quote!(HTTPError), "h_t_t_p_error"),
            (parse_quote!(r#type), "type"),
        ];
        for (variant, label) in cases {
            assert_eq!(default_label(&variant), label);
        }
    }

    #[test]
    fn rejects_types_that_are_not_one_value() {
        let inputs: [syn::DeriveInput; 5] = [
            parse_quote! { struct Money { amount: i64, currency: String } },
            parse_quote! { struct Pair(i64, i64); },
            parse_quote! { struct Unit; },
            parse_quote! { enum Never {} },
            parse_quote! { union Bits { int: i32, float: f32 } },
        ];
        for input in inputs {
            assert_eq!(
                error_of(input),
                "`IntoValue` and `FromValue` can be derived for a struct with one field \
                 or an enum whose variants have no fields"
            );
        }
    }

    #[test]
    fn rejects_generic_types() {
        let message = error_of(parse_quote! { struct Id<T>(T); });
        assert_eq!(
            message,
            "`IntoValue` and `FromValue` cannot be derived for a generic type"
        );
    }

    #[test]
    fn rejects_variants_with_fields() {
        let message = error_of(parse_quote! { enum Role { Admin, Custom(String) } });
        assert_eq!(message, "a variant stored as its label cannot have fields");
    }

    // drizzle-kit/tests/postgres/pg-enums.test.ts:2444
    #[test]
    fn rejects_two_variants_with_one_label() {
        let message = error_of(parse_quote! {
            enum Status {
                Closed,
                #[mizzle(label = "closed")]
                Done,
            }
        });
        assert_eq!(message, "`Closed` already has the label `closed`");
    }

    #[test]
    fn rejects_a_wrong_pg_enum() {
        let cases: [(syn::DeriveInput, &str); 5] = [
            (
                parse_quote! { #[pg_enum(schema = "shop")] enum Status { Done } },
                "a Postgres enum needs a name: #[pg_enum(name = \"..\")]",
            ),
            (
                parse_quote! { #[pg_enum(label = "status")] enum Status { Done } },
                "unknown pg_enum attribute, expected `name` or `schema`",
            ),
            (
                parse_quote! { #[pg_enum(name = "id")] struct OrderId(i64); },
                "#[pg_enum(name = \"..\")] belongs on an enum",
            ),
            (
                parse_quote! { struct OrderId(#[pg_enum(name = "id")] i64); },
                "#[pg_enum(name = \"..\")] belongs on an enum",
            ),
            (
                parse_quote! { enum Status { #[pg_enum(name = "done")] Done } },
                "#[pg_enum(name = \"..\")] belongs on an enum",
            ),
        ];
        for (input, message) in cases {
            assert_eq!(error_of(input), message);
        }
    }

    #[test]
    fn rejects_an_unknown_attribute() {
        let message = error_of(parse_quote! {
            enum Status {
                #[mizzle(name = "closed")]
                Done,
            }
        });
        assert_eq!(message, "unknown mizzle attribute, expected `label`");
    }

    #[test]
    fn rejects_a_label_outside_an_enum_variant() {
        let inputs: [syn::DeriveInput; 3] = [
            parse_quote! { #[mizzle(label = "id")] struct OrderId(i64); },
            parse_quote! { struct OrderId(#[mizzle(label = "id")] i64); },
            parse_quote! { #[mizzle(label = "status")] enum Status { Done } },
        ];
        for input in inputs {
            assert_eq!(
                error_of(input),
                "#[mizzle(label = \"..\")] belongs on an enum variant"
            );
        }
    }
}
