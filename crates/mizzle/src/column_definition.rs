//! What a migration writes for a column besides its type:
//! [`ColumnInfo::default_sql`] and [`ColumnInfo::generated_sql`].

use crate::literal::default_literal;
use crate::{Cell, ColumnInfo};

impl ColumnInfo {
    /// The default of the column as `create table` takes it after `default`, or
    /// `None` without a `#[column(default = ..)]`.
    ///
    /// A value is a literal without a cast, as Drizzle writes it, and a
    /// [`sql!`](crate::sql!) is its own text, with its values as literals. The
    /// literals need the setting `standard_conforming_strings`, which is on
    /// unless somebody turned it off.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     #[column(default = "it's new")]
    ///     note: String,
    ///     #[column(default = sql!("floor(random() * {})", 100))]
    ///     lucky_number: i32,
    /// }
    ///
    /// let defaults: Vec<_> = <UserTable>::COLUMNS
    ///     .iter()
    ///     .map(|column| column.default_sql())
    ///     .collect();
    /// assert_eq!(
    ///     defaults,
    ///     [
    ///         None,
    ///         Some("'it''s new'".to_owned()),
    ///         Some("floor(random() * 100)".to_owned()),
    ///     ]
    /// );
    /// ```
    #[must_use]
    pub fn default_sql(&self) -> Option<String> {
        let default_value = self.default_value?;
        definition_sql(default_value())
    }

    /// What Postgres computes the column from, as `generated always as (..)` takes it, or
    /// `None` without a `#[column(generated = ..)]`.
    ///
    /// The columns stand with their table in front, as Drizzle writes them, and values are
    /// literals.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     email: String,
    ///     #[column(generated = sql!("split_part({}, {}, 2)", users.email, "@"))]
    ///     email_domain: String,
    /// }
    ///
    /// let [email, email_domain] = <UserTable>::COLUMNS else {
    ///     unreachable!("the struct has two fields")
    /// };
    /// assert_eq!(email.generated_sql(), None);
    /// assert_eq!(
    ///     email_domain.generated_sql().unwrap(),
    ///     r#"split_part("users"."email", '@', 2)"#
    /// );
    /// ```
    #[must_use]
    pub fn generated_sql(&self) -> Option<String> {
        let generated_value = self.generated_value?;
        definition_sql(generated_value())
    }
}

/// `cell` in the definition of a column, where values are literals.
fn definition_sql(cell: Cell) -> Option<String> {
    match cell {
        Cell::Default => None,
        Cell::Value(value) => Some(default_literal(&value)),
        Cell::Sql(sql) => Some(sql.into_text_without_params()),
    }
}
