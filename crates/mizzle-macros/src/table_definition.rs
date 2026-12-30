//! What `#[derive(Table)]` reads: the struct and its `#[table]` and
//! `#[column]` attributes, checked for mistakes. `table.rs` writes the code for
//! it.

use quote::format_ident;
use syn::ext::IdentExt;
use syn::meta::ParseNestedMeta;
use syn::punctuated::Punctuated;
use syn::token::Comma;
use syn::{Data, DeriveInput, Expr, Field, Fields, Ident, LitStr, Path, Type, Visibility};

use crate::identity::{IdentityDefinition, IdentityKind};

const NEEDS_NAMED_FIELDS: &str = "#[derive(Table)] needs a struct with named fields";

/// A struct with `#[derive(Table)]`.
pub(crate) struct TableDefinition<'a> {
    /// The struct, which holds one row.
    pub(crate) row: &'a Ident,
    pub(crate) visibility: &'a Visibility,
    /// The SQL name.
    pub(crate) name: LitStr,
    pub(crate) schema: Option<LitStr>,
    /// The generated type, such as `OrderTable`.
    pub(crate) type_ident: Ident,
    /// The generated constant, such as `orders`.
    pub(crate) value_ident: Ident,
    pub(crate) source: Source,
    pub(crate) columns: Vec<ColumnDefinition<'a>>,
}

/// Where the rows that the struct describes come from.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Source {
    /// A table of the database.
    Table,
    /// `view`: a view of the database, which queries only read.
    View,
    /// `subquery`: another query.
    Subquery,
}

/// One field of the struct, read as a column.
pub(crate) struct ColumnDefinition<'a> {
    pub(crate) field: &'a Ident,
    pub(crate) ty: &'a Type,
    /// The SQL name.
    pub(crate) name: String,
    pub(crate) sql_type: Option<SqlType>,
    pub(crate) primary_key: bool,
    pub(crate) generated: Generated,
    /// `default = ..`: the default in the database.
    pub(crate) default: Option<Expr>,
    default_fn: Option<Path>,
    pub(crate) on_update_fn: Option<Path>,
}

/// The type in `sql_type = "varchar(10)[]"`.
pub(crate) struct SqlType {
    /// The type without the brackets of an array.
    pub(crate) name: String,
    /// The number of brackets.
    pub(crate) dimensions: usize,
}

impl SqlType {
    fn parse(literal: &LitStr) -> syn::Result<Self> {
        let text = literal.value();
        let mut name = text.trim();
        let mut dimensions = 0;
        while let Some(element) = without_brackets(name) {
            name = element;
            dimensions += 1;
        }
        if name.is_empty() {
            return Err(syn::Error::new_spanned(
                literal,
                "`sql_type` needs a Postgres type, such as `varchar(10)`",
            ));
        }
        Ok(Self {
            name: name.to_owned(),
            dimensions,
        })
    }

    /// Whether the type is an integer that takes the next number of a sequence.
    fn is_serial(&self) -> bool {
        ["smallserial", "serial", "bigserial"]
            .iter()
            .any(|serial| self.name.eq_ignore_ascii_case(serial))
    }
}

/// `sql_type` without the `[]` or `[3]` at its end, or `None` when it has none.
/// Postgres ignores the number.
fn without_brackets(sql_type: &str) -> Option<&str> {
    let (element, length) = sql_type.strip_suffix(']')?.rsplit_once('[')?;
    let is_length = length.chars().all(|c| c.is_ascii_digit());
    is_length.then(|| element.trim_end())
}

/// Whether Postgres generates the values of a column.
pub(crate) enum Generated {
    No,
    /// `generated_always_as_identity` or `generated_by_default_as_identity`: Postgres
    /// numbers the rows.
    Identity(Box<IdentityDefinition>),
    /// `generated = ..`: Postgres computes the value from this.
    Expression(Box<Expr>),
}

impl Generated {
    /// Takes what the attribute `meta` says, unless another one said it already.
    fn set(&mut self, generated: Self, meta: &ParseNestedMeta<'_>) -> syn::Result<()> {
        if !matches!(self, Self::No) {
            return Err(meta.error(
                "Postgres generates a column in one way: keep one of \
                 `generated_always_as_identity`, `generated_by_default_as_identity` \
                 and `generated`",
            ));
        }
        *self = generated;
        Ok(())
    }
}

/// What `#[table(..)]` says.
struct TableAttributes {
    name: LitStr,
    schema: Option<LitStr>,
    ident: Option<Ident>,
    source: Source,
}

impl<'a> TableDefinition<'a> {
    pub(crate) fn parse(input: &'a DeriveInput) -> syn::Result<Self> {
        let fields = named_fields(input)?;
        if !input.generics.params.is_empty() {
            return Err(syn::Error::new_spanned(
                &input.generics,
                "#[derive(Table)] does not support generics",
            ));
        }
        let attributes = TableAttributes::parse(input)?;
        let value_ident = attributes.value_ident()?;
        let columns = fields
            .iter()
            .map(ColumnDefinition::parse)
            .collect::<syn::Result<Vec<_>>>()?;
        for column in &columns {
            match attributes.source {
                Source::Table => {}
                Source::View => column.refuse_table_attributes("view")?,
                Source::Subquery => column.refuse_table_attributes("subquery")?,
            }
        }
        Ok(Self {
            row: &input.ident,
            visibility: &input.vis,
            name: attributes.name,
            schema: attributes.schema,
            type_ident: format_ident!("{}Table", input.ident),
            value_ident,
            source: attributes.source,
            columns,
        })
    }
}

fn named_fields(input: &DeriveInput) -> syn::Result<&Punctuated<Field, Comma>> {
    if let Data::Struct(data) = &input.data
        && let Fields::Named(fields) = &data.fields
    {
        return Ok(&fields.named);
    }
    Err(syn::Error::new_spanned(&input.ident, NEEDS_NAMED_FIELDS))
}

impl TableAttributes {
    fn parse(input: &DeriveInput) -> syn::Result<Self> {
        let mut name: Option<LitStr> = None;
        let mut schema: Option<LitStr> = None;
        let mut ident: Option<Ident> = None;
        let mut source = Source::Table;
        for attr in input
            .attrs
            .iter()
            .filter(|attr| attr.path().is_ident("table"))
        {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("name") {
                    name = Some(meta.value()?.parse()?);
                } else if meta.path.is_ident("schema") {
                    schema = Some(meta.value()?.parse()?);
                } else if meta.path.is_ident("ident") {
                    ident = Some(meta.value()?.parse()?);
                } else if meta.path.is_ident("view") || meta.path.is_ident("subquery") {
                    if source != Source::Table {
                        return Err(meta.error(
                            "a view is in the database, a subquery is not: remove `view` or `subquery`",
                        ));
                    }
                    source = if meta.path.is_ident("view") {
                        Source::View
                    } else {
                        Source::Subquery
                    };
                } else {
                    return Err(meta.error(
                        "unknown table attribute, expected `name`, `schema`, `ident`, `view` or `subquery`",
                    ));
                }
                Ok(())
            })?;
        }
        let Some(name) = name else {
            return Err(syn::Error::new_spanned(
                &input.ident,
                r#"#[derive(Table)] needs the SQL table name: add #[table(name = "...")]"#,
            ));
        };
        if source == Source::Subquery
            && let Some(schema) = &schema
        {
            return Err(syn::Error::new_spanned(
                schema,
                "a subquery is not in a schema: remove `schema` or `subquery`",
            ));
        }
        Ok(Self {
            name,
            schema,
            ident,
            source,
        })
    }

    /// The name of the generated table value: `ident = ..` when given, else the
    /// SQL table name.
    fn value_ident(&self) -> syn::Result<Ident> {
        if let Some(ident) = &self.ident {
            return Ok(ident.clone());
        }
        let name = self.name.value();
        match syn::parse_str::<Ident>(&name) {
            Ok(mut ident) => {
                ident.set_span(self.name.span());
                Ok(ident)
            }
            Err(_) => Err(syn::Error::new_spanned(
                &self.name,
                format!(
                    "table name `{name}` is not a Rust identifier: \
                     add `ident = <name>` to #[table(..)] to name the table value"
                ),
            )),
        }
    }
}

/// The value in `default = 10`.
fn parse_default(meta: &ParseNestedMeta<'_>) -> syn::Result<Expr> {
    meta.value().and_then(|value| value.parse()).map_err(|_| {
        meta.error(
            "`default` needs a value, such as `default = 10`, `default = first_status()` \
             or `default = sql!(\"now()\")`",
        )
    })
}

/// The expression in `generated = sql!(..)`.
fn parse_generated(meta: &ParseNestedMeta<'_>) -> syn::Result<Expr> {
    meta.value().and_then(|value| value.parse()).map_err(|_| {
        meta.error(
            "`generated` needs the expression that Postgres computes, such as \
             `generated = sql!(\"lower({})\", users.email)`",
        )
    })
}

impl<'a> ColumnDefinition<'a> {
    fn parse(field: &'a Field) -> syn::Result<Self> {
        let Some(ident) = &field.ident else {
            return Err(syn::Error::new_spanned(field, NEEDS_NAMED_FIELDS));
        };
        let mut name = ident.unraw().to_string();
        let mut sql_type = None;
        let mut primary_key = false;
        let mut generated = Generated::No;
        let mut default = None;
        let mut default_fn = None;
        let mut on_update_fn = None;
        for attr in field
            .attrs
            .iter()
            .filter(|attr| attr.path().is_ident("column"))
        {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("name") {
                    name = meta.value()?.parse::<LitStr>()?.value();
                } else if meta.path.is_ident("sql_type") {
                    sql_type = Some(SqlType::parse(&meta.value()?.parse()?)?);
                } else if meta.path.is_ident("primary_key") {
                    primary_key = true;
                } else if meta.path.is_ident("generated_always_as_identity") {
                    let identity = IdentityDefinition::parse(IdentityKind::Always, &meta)?;
                    generated.set(Generated::Identity(Box::new(identity)), &meta)?;
                } else if meta.path.is_ident("generated_by_default_as_identity") {
                    let identity = IdentityDefinition::parse(IdentityKind::ByDefault, &meta)?;
                    generated.set(Generated::Identity(Box::new(identity)), &meta)?;
                } else if meta.path.is_ident("generated") {
                    let expression = Box::new(parse_generated(&meta)?);
                    generated.set(Generated::Expression(expression), &meta)?;
                } else if meta.path.is_ident("default") {
                    default = Some(parse_default(&meta)?);
                } else if meta.path.is_ident("default_fn") {
                    default_fn = Some(meta.value()?.parse()?);
                } else if meta.path.is_ident("on_update_fn") {
                    on_update_fn = Some(meta.value()?.parse()?);
                } else {
                    return Err(meta.error(
                        "unknown column attribute, expected `name`, `sql_type`, `primary_key`, \
                         `generated_always_as_identity`, `generated_by_default_as_identity`, \
                         `generated`, `default`, `default_fn` or `on_update_fn`",
                    ));
                }
                Ok(())
            })?;
        }
        let column = Self {
            field: ident,
            ty: &field.ty,
            name,
            sql_type,
            primary_key,
            generated,
            default,
            default_fn,
            on_update_fn,
        };
        if column.is_filled_by_postgres() && column.has_fill_attribute() {
            return Err(syn::Error::new_spanned(
                ident,
                "Postgres generates the value of this column: \
                 remove `default`, `default_fn` and `on_update_fn`",
            ));
        }
        Ok(column)
    }

    /// The function that fills the column when an insert leaves it out. The
    /// order is Drizzle's: `default_fn`, the default in the database, then
    /// `on_update_fn`.
    pub(crate) fn insert_fn(&self) -> Option<&Path> {
        if self.default_fn.is_some() || self.default.is_some() {
            return self.default_fn.as_ref();
        }
        self.on_update_fn.as_ref()
    }

    /// Whether Postgres fills the column when an insert leaves it out. A
    /// `default_fn` does not count: only a `PartialRow` calls it.
    pub(crate) fn has_database_default(&self) -> bool {
        self.is_filled_by_postgres() || self.default.is_some() || self.is_serial()
    }

    pub(crate) fn is_serial(&self) -> bool {
        self.sql_type.as_ref().is_some_and(SqlType::is_serial)
    }

    fn is_filled_by_postgres(&self) -> bool {
        !matches!(self.generated, Generated::No)
    }

    /// Whether an attribute says who fills the column when a query leaves it
    /// out.
    fn has_fill_attribute(&self) -> bool {
        self.default.is_some() || self.default_fn.is_some() || self.on_update_fn.is_some()
    }

    /// Refuses the attributes that only a column of a table has, in a view or a
    /// subquery (`source`).
    fn refuse_table_attributes(&self, source: &str) -> syn::Result<()> {
        let mistake = if self.primary_key {
            format!("a {source} has no primary key: remove `primary_key`")
        } else if self.sql_type.is_some() {
            format!("the query of a {source} gives the types of its columns: remove `sql_type`")
        } else if self.is_filled_by_postgres() {
            format!("nothing writes the columns of a {source}: remove the `generated` attribute")
        } else if self.has_fill_attribute() {
            format!(
                "nothing writes the columns of a {source}: \
                 remove `default`, `default_fn` and `on_update_fn`"
            )
        } else {
            return Ok(());
        };
        Err(syn::Error::new_spanned(self.field, mistake))
    }
}

#[cfg(test)]
mod tests {
    use syn::parse_quote;

    use super::SqlType;
    use crate::table::expand;

    fn error_of(input: syn::DeriveInput) -> String {
        expand(&input).unwrap_err().to_string()
    }

    #[test]
    fn rejects_enums() {
        let message = error_of(parse_quote! {
            #[table(name = "orders")]
            enum Order { Placed }
        });
        assert_eq!(message, "#[derive(Table)] needs a struct with named fields");
    }

    #[test]
    fn rejects_tuple_structs() {
        let message = error_of(parse_quote! {
            #[table(name = "orders")]
            struct Order(i64);
        });
        assert_eq!(message, "#[derive(Table)] needs a struct with named fields");
    }

    #[test]
    fn rejects_generic_structs() {
        let message = error_of(parse_quote! {
            #[table(name = "orders")]
            struct Order<T> { id: T }
        });
        assert_eq!(message, "#[derive(Table)] does not support generics");
    }

    #[test]
    fn requires_table_name() {
        let message = error_of(parse_quote! {
            struct Order { id: i64 }
        });
        assert_eq!(
            message,
            r#"#[derive(Table)] needs the SQL table name: add #[table(name = "...")]"#
        );
    }

    #[test]
    fn requires_ident_when_name_is_not_a_rust_identifier() {
        let message = error_of(parse_quote! {
            #[table(name = "order-lines")]
            struct Line { id: i64 }
        });
        assert_eq!(
            message,
            "table name `order-lines` is not a Rust identifier: \
             add `ident = <name>` to #[table(..)] to name the table value"
        );
    }

    #[test]
    fn rejects_unknown_table_attribute() {
        let message = error_of(parse_quote! {
            #[table(name = "orders", label = "x")]
            struct Order { id: i64 }
        });
        assert_eq!(
            message,
            "unknown table attribute, expected `name`, `schema`, `ident`, `view` or `subquery`"
        );
    }

    #[test]
    fn rejects_a_view_that_is_a_subquery() {
        let message = error_of(parse_quote! {
            #[table(view, subquery, name = "totals")]
            struct Total { total: i64 }
        });
        assert_eq!(
            message,
            "a view is in the database, a subquery is not: remove `view` or `subquery`"
        );
    }

    #[test]
    fn rejects_a_view_with_a_primary_key() {
        let message = error_of(parse_quote! {
            #[table(view, name = "totals")]
            struct Total {
                #[column(primary_key)]
                id: i64,
            }
        });
        assert_eq!(message, "a view has no primary key: remove `primary_key`");
    }

    #[test]
    fn rejects_a_view_with_a_generated_column() {
        let message = error_of(parse_quote! {
            #[table(view, name = "totals")]
            struct Total {
                #[column(generated = sql!("1"))]
                total: i64,
            }
        });
        assert_eq!(
            message,
            "nothing writes the columns of a view: remove the `generated` attribute"
        );
    }

    #[test]
    fn rejects_a_subquery_with_a_schema() {
        let message = error_of(parse_quote! {
            #[table(subquery, schema = "shop", name = "totals")]
            struct Total { total: i64 }
        });
        assert_eq!(
            message,
            "a subquery is not in a schema: remove `schema` or `subquery`"
        );
    }

    #[test]
    fn rejects_a_subquery_with_a_primary_key() {
        let message = error_of(parse_quote! {
            #[table(subquery, name = "totals")]
            struct Total {
                #[column(primary_key)]
                id: i64,
            }
        });
        assert_eq!(
            message,
            "a subquery has no primary key: remove `primary_key`"
        );
    }

    #[test]
    fn rejects_a_subquery_with_a_generated_column() {
        let message = error_of(parse_quote! {
            #[table(subquery, name = "totals")]
            struct Total {
                #[column(generated = sql!("1"))]
                total: i64,
            }
        });
        assert_eq!(
            message,
            "nothing writes the columns of a subquery: remove the `generated` attribute"
        );
    }

    #[test]
    fn rejects_a_view_with_a_sql_type() {
        let message = error_of(parse_quote! {
            #[table(view, name = "totals")]
            struct Total {
                #[column(sql_type = "bigint")]
                total: i64,
            }
        });
        assert_eq!(
            message,
            "the query of a view gives the types of its columns: remove `sql_type`"
        );
    }

    #[test]
    fn rejects_an_empty_sql_type() {
        for sql_type in ["", " ", "[]"] {
            let message = error_of(parse_quote! {
                #[table(name = "orders")]
                struct Order {
                    #[column(sql_type = #sql_type)]
                    total: i64,
                }
            });
            assert_eq!(
                message,
                "`sql_type` needs a Postgres type, such as `varchar(10)`"
            );
        }
    }

    #[test]
    fn splits_the_brackets_from_a_sql_type() {
        let cases = [
            ("varchar(10)", ("varchar(10)", 0)),
            ("text[]", ("text", 1)),
            ("integer[3] [3]", ("integer", 2)),
            ("odd[x]", ("odd[x]", 0)),
        ];
        for (text, (name, dimensions)) in cases {
            let sql_type = SqlType::parse(&parse_quote!(#text)).unwrap();
            assert_eq!(
                (sql_type.name.as_str(), sql_type.dimensions),
                (name, dimensions)
            );
        }
    }

    #[test]
    fn rejects_unknown_column_attribute() {
        let message = error_of(parse_quote! {
            #[table(name = "orders")]
            struct Order {
                #[column(default_now)]
                created_at: i64,
            }
        });
        assert_eq!(
            message,
            "unknown column attribute, expected `name`, `sql_type`, `primary_key`, \
             `generated_always_as_identity`, `generated_by_default_as_identity`, \
             `generated`, `default`, `default_fn` or `on_update_fn`"
        );
    }

    #[test]
    fn rejects_a_default_without_a_value() {
        let message = error_of(parse_quote! {
            #[table(name = "orders")]
            struct Order {
                #[column(default)]
                total: i64,
            }
        });
        assert_eq!(
            message,
            "`default` needs a value, such as `default = 10`, `default = first_status()` \
             or `default = sql!(\"now()\")`"
        );
    }

    // Needs syn's feature `full`. Without it here, the derive reads the array only when
    // another crate of the build turns the feature on.
    #[test]
    fn reads_a_default_with_an_array_in_it() {
        let input: syn::DeriveInput = parse_quote! {
            #[table(name = "posts")]
            struct Post {
                #[column(default = texts(&["new"]))]
                tags: Vec<String>,
            }
        };
        assert!(expand(&input).is_ok());
    }

    #[test]
    fn rejects_a_generated_column_without_an_expression() {
        let message = error_of(parse_quote! {
            #[table(name = "users")]
            struct User {
                #[column(generated)]
                email_domain: String,
            }
        });
        assert_eq!(
            message,
            "`generated` needs the expression that Postgres computes, such as \
             `generated = sql!(\"lower({})\", users.email)`"
        );
    }

    #[test]
    fn rejects_a_column_that_is_generated_in_two_ways() {
        let columns: [syn::Field; 3] = [
            parse_quote! {
                #[column(generated_always_as_identity, generated_by_default_as_identity)]
                id: i64
            },
            parse_quote! {
                #[column(generated_always_as_identity, generated = sql!("1"))]
                id: i64
            },
            parse_quote! {
                #[column(generated = sql!("1"))]
                #[column(generated_by_default_as_identity)]
                id: i64
            },
        ];
        for column in columns {
            let message = error_of(parse_quote! {
                #[table(name = "orders")]
                struct Order { #column }
            });
            assert_eq!(
                message,
                "Postgres generates a column in one way: keep one of \
                 `generated_always_as_identity`, `generated_by_default_as_identity` \
                 and `generated`"
            );
        }
    }

    #[test]
    fn rejects_a_default_beside_an_expression() {
        let message = error_of(parse_quote! {
            #[table(name = "lines")]
            struct Line {
                #[column(generated = sql!("1"), default = 1)]
                total: i32,
            }
        });
        assert_eq!(
            message,
            "Postgres generates the value of this column: \
             remove `default`, `default_fn` and `on_update_fn`"
        );
    }

    #[test]
    fn rejects_a_default_for_a_generated_column() {
        let message = error_of(parse_quote! {
            #[table(name = "orders")]
            struct Order {
                #[column(generated_always_as_identity, default_fn = next_id)]
                id: i64,
            }
        });
        assert_eq!(
            message,
            "Postgres generates the value of this column: \
             remove `default`, `default_fn` and `on_update_fn`"
        );
    }

    #[test]
    fn rejects_a_default_for_a_column_that_is_numbered_by_default() {
        let message = error_of(parse_quote! {
            #[table(name = "orders")]
            struct Order {
                #[column(generated_by_default_as_identity, default = 1)]
                id: i64,
            }
        });
        assert_eq!(
            message,
            "Postgres generates the value of this column: \
             remove `default`, `default_fn` and `on_update_fn`"
        );
    }

    #[test]
    fn rejects_a_view_with_a_column_that_is_numbered_by_default() {
        let message = error_of(parse_quote! {
            #[table(view, name = "totals")]
            struct Total {
                #[column(generated_by_default_as_identity)]
                id: i64,
            }
        });
        assert_eq!(
            message,
            "nothing writes the columns of a view: remove the `generated` attribute"
        );
    }

    #[test]
    fn rejects_an_unknown_identity_option() {
        let message = error_of(parse_quote! {
            #[table(name = "orders")]
            struct Order {
                #[column(generated_always_as_identity(start = 100))]
                id: i64,
            }
        });
        assert_eq!(
            message,
            "unknown identity option, expected `name`, `increment`, `min_value`, \
             `max_value`, `start_with`, `cache` or `cycle`"
        );
    }

    #[test]
    fn rejects_a_view_with_an_update_function() {
        let message = error_of(parse_quote! {
            #[table(view, name = "totals")]
            struct Total {
                #[column(on_update_fn = now)]
                updated_at: i64,
            }
        });
        assert_eq!(
            message,
            "nothing writes the columns of a view: \
             remove `default`, `default_fn` and `on_update_fn`"
        );
    }
}
