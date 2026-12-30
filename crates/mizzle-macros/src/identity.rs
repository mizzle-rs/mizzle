//! The attributes `generated_always_as_identity` and `generated_by_default_as_identity`
//! of a column: what they say, and the `mizzle::Identity` written for them.

use proc_macro2::TokenStream;
use quote::quote;
use syn::meta::ParseNestedMeta;
use syn::{Expr, LitStr, token};

use crate::option;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum IdentityKind {
    Always,
    ByDefault,
}

/// An identity column. An option that is `None` is not in the attribute.
pub(crate) struct IdentityDefinition {
    pub(crate) kind: IdentityKind,
    sequence_name: Option<LitStr>,
    increment: Option<Expr>,
    min_value: Option<Expr>,
    max_value: Option<Expr>,
    start_with: Option<Expr>,
    cache: Option<Expr>,
    cycle: bool,
}

impl IdentityDefinition {
    /// Reads the options in the parentheses after the attribute `meta`, if it has any.
    pub(crate) fn parse(kind: IdentityKind, meta: &ParseNestedMeta<'_>) -> syn::Result<Self> {
        let mut identity = Self {
            kind,
            sequence_name: None,
            increment: None,
            min_value: None,
            max_value: None,
            start_with: None,
            cache: None,
            cycle: false,
        };
        if !meta.input.peek(token::Paren) {
            return Ok(identity);
        }
        meta.parse_nested_meta(|option| {
            if option.path.is_ident("name") {
                identity.sequence_name = Some(option.value()?.parse()?);
            } else if option.path.is_ident("increment") {
                identity.increment = Some(option.value()?.parse()?);
            } else if option.path.is_ident("min_value") {
                identity.min_value = Some(option.value()?.parse()?);
            } else if option.path.is_ident("max_value") {
                identity.max_value = Some(option.value()?.parse()?);
            } else if option.path.is_ident("start_with") {
                identity.start_with = Some(option.value()?.parse()?);
            } else if option.path.is_ident("cache") {
                identity.cache = Some(option.value()?.parse()?);
            } else if option.path.is_ident("cycle") {
                identity.cycle = true;
            } else {
                return Err(option.error(
                    "unknown identity option, expected `name`, `increment`, `min_value`, \
                     `max_value`, `start_with`, `cache` or `cycle`",
                ));
            }
            Ok(())
        })?;
        Ok(identity)
    }

    /// The `mizzle::Identity` of the column.
    pub(crate) fn expand(&self) -> TokenStream {
        let kind = match self.kind {
            IdentityKind::Always => quote!(Always),
            IdentityKind::ByDefault => quote!(ByDefault),
        };
        let sequence_name = option(self.sequence_name.as_ref());
        let increment = option(self.increment.as_ref());
        let min_value = option(self.min_value.as_ref());
        let max_value = option(self.max_value.as_ref());
        let start_with = option(self.start_with.as_ref());
        let cache = option(self.cache.as_ref());
        let cycle = self.cycle;
        quote! {
            ::mizzle::Identity {
                kind: ::mizzle::IdentityKind::#kind,
                sequence_name: #sequence_name,
                options: ::mizzle::SequenceOptions {
                    increment: #increment,
                    min_value: #min_value,
                    max_value: #max_value,
                    start_with: #start_with,
                    cache: #cache,
                    cycle: #cycle,
                },
            }
        }
    }
}
