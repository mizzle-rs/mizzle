//! [`QueryComment`]: the comment at the end of a query, ported from Drizzle's
//! `sqlCommenter` (`drizzle-orm/src/sql/sql.ts:910`).
//!
//! Its text comes from the caller at run time, so it is escaped here: it cannot
//! end the comment, nor open one inside it.

use core::fmt::{Display, Write as _};

use crate::sql::SqlWriter;

/// A comment for the end of a query, which Postgres ignores but shows in its
/// logs and in `pg_stat_activity`. The `comment` method of each builder takes
/// one, such as [`Select::comment`](crate::Select::comment).
///
/// It converts from two forms:
///
/// - A list of keys and values, in the format of
///   [sqlcommenter](https://google.github.io/sqlcommenter), which monitoring
///   tools read. The tags are percent-encoded and sorted. One with an empty
///   value is left out.
/// - A text. A space is put into each `/*` and `*/`, and after a `/` at the end.
///
/// A comment without tags or text adds nothing to the query.
///
/// ```
/// use mizzle::QueryComment;
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
/// }
///
/// let tags = QueryComment::from([("route", "/users"), ("action", "list")]);
/// let (sql, _) = select(()).from(users).comment(tags).to_sql();
/// assert_eq!(sql, r#"select "id" from "users" /*action='list',route='%2Fusers'*/"#);
///
/// let (sql, _) = select(()).from(users).comment("nightly job").to_sql();
/// assert_eq!(sql, r#"select "id" from "users" /*nightly job*/"#);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QueryComment {
    /// What stands between `/*` and `*/`, already escaped.
    escaped: String,
}

impl QueryComment {
    fn from_tags<K: AsRef<str>, V: Display>(tags: impl IntoIterator<Item = (K, V)>) -> Self {
        let mut encoded_tags = Vec::new();
        for (key, value) in tags {
            let value = value.to_string();
            if !value.is_empty() {
                encoded_tags.push(format!("{}='{}'", encode(key.as_ref()), encode(&value)));
            }
        }
        encoded_tags.sort();
        Self {
            escaped: encoded_tags.join(","),
        }
    }

    /// Appends ` /*<comment>*/`, or nothing for an empty comment.
    pub(crate) fn write_sql(&self, writer: &mut SqlWriter<'_>) {
        if self.escaped.is_empty() {
            return;
        }
        writer.push_str(" /*");
        writer.push_str(&self.escaped);
        writer.push_str("*/");
    }
}

impl From<&str> for QueryComment {
    fn from(text: &str) -> Self {
        let mut escaped = text.replace("/*", "/ *").replace("*/", "* /");
        // Followed by the closing `*/`, it would open a nested comment.
        if escaped.ends_with('/') {
            escaped.push(' ');
        }
        Self { escaped }
    }
}

impl From<String> for QueryComment {
    fn from(text: String) -> Self {
        Self::from(text.as_str())
    }
}

impl<K: AsRef<str>, V: Display, const N: usize> From<[(K, V); N]> for QueryComment {
    fn from(tags: [(K, V); N]) -> Self {
        Self::from_tags(tags)
    }
}

impl<K: AsRef<str>, V: Display> From<Vec<(K, V)>> for QueryComment {
    fn from(tags: Vec<(K, V)>) -> Self {
        Self::from_tags(tags)
    }
}

/// Percent-encodes `text` as JavaScript's `encodeURIComponent` does, and puts a
/// backslash before each `'`, as sqlcommenter asks.
fn encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' => encoded.push(char::from(byte)),
            b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'(' | b')' => encoded.push(char::from(byte)),
            b'\'' => encoded.push_str("\\'"),
            _ => {
                // Writing to a `String` cannot fail.
                let _ = write!(encoded, "%{byte:02X}");
            }
        }
    }
    encoded
}
