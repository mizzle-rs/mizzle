//! [`identifier`]: a name that is known only at run time, Drizzle's
//! `sql.identifier`.

use crate::Sql;
use crate::type_rules::{Nested, SqlArg};

/// A quoted name for [`sql!`](crate::sql!), such as a table or a column that is
/// known only at run time.
///
/// It renders as `"name"`, with each `"` inside doubled, so it is always one
/// name and never other SQL. For a table or a column with a `#[derive(Table)]`
/// struct, pass the table value or the column itself.
///
/// Nothing checks which table or column the name means. A name from a user can
/// read a column that they must not see, so compare it with a list of allowed
/// names first. Postgres cuts a name after 63 bytes.
///
/// ```
/// use mizzle::prelude::*;
///
/// let partition = format!("events_{}", 2026);
/// let (sql, _) = sql!("truncate {}", identifier(partition)).to_sql();
/// assert_eq!(sql, r#"truncate "events_2026""#);
///
/// let (sql, _) = sql!("truncate {}.{}", identifier("shop"), identifier(r#"a"b"#)).to_sql();
/// assert_eq!(sql, r#"truncate "shop"."a""b""#);
/// ```
pub fn identifier(name: impl Into<String>) -> Identifier {
    Identifier(name.into())
}

/// A name that [`sql!`](crate::sql!) quotes. Created by [`identifier`].
///
/// ```
/// use mizzle::Identifier;
/// use mizzle::prelude::*;
///
/// fn partition_of(year: i32) -> Identifier {
///     identifier(format!("events_{year}"))
/// }
///
/// let (sql, _) = sql!("select count(*) from {}", partition_of(2026)).to_sql();
/// assert_eq!(sql, r#"select count(*) from "events_2026""#);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use = "an identifier is an argument of `sql!`"]
pub struct Identifier(String);

impl<S> SqlArg<S, Nested> for Identifier {
    fn append_to(self, sql: &mut Sql) {
        sql.push_identifier(self.0);
    }
}
