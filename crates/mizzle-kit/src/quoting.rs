//! How a name or a text is written in SQL.

use crate::schema_entities::DEFAULT_SCHEMA;

/// A name in quotes.
pub(crate) fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Several names, for the columns of a constraint.
pub(crate) fn quoted_list(names: &[String]) -> String {
    let names: Vec<String> = names.iter().map(|name| quoted(name)).collect();
    names.join(",")
}

/// The name of a table, an index, an enum and so on, with its schema in front, except in
/// `public`.
pub(crate) fn name_in_schema(schema: &str, name: &str) -> String {
    if schema == DEFAULT_SCHEMA {
        quoted(name)
    } else {
        format!("{}.{}", quoted(schema), quoted(name))
    }
}

/// A text as a literal, such as the label of an enum.
pub(crate) fn text_literal(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}
