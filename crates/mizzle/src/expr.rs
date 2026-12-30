//! [`Expr`]: a typed piece of SQL in a query, Drizzle's `SQL<T>`.

use core::fmt;
use core::marker::PhantomData;

use crate::Sql;

/// A piece of SQL that yields a `V`, in a query whose FROM set is `S`.
///
/// [`sql!`](crate::sql!) builds one from a template, and a
/// [`Condition`](crate::Condition) is an `Expr<bool, S>`. An expression is a
/// condition for `where_` when `V` is `bool`, and the right side of a
/// comparison with a column that holds `V`. Both `V` and `S` are usually
/// inferred from where the expression is used.
///
/// An expression can be empty, such as [`and`](crate::and) of no
/// conditions. An empty condition renders no `where` clause in a select, and
/// is an error in an update or a delete.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
/// }
///
/// let short_name: Expr<bool, UserTable> = sql!("length({}) < {}", users.name, 5);
/// let (sql, params) = select(()).from(users).where_(short_name).to_sql();
/// assert_eq!(
///     sql,
///     r#"select "id", "name" from "users" where length("users"."name") < $1"#
/// );
/// assert_eq!(params, [Value::I32(5)]);
/// ```
#[must_use = "an expression does nothing until it is used in a query"]
pub struct Expr<V, S> {
    sql: Sql,
    types: PhantomData<fn() -> (V, S)>,
}

impl<V, S> Expr<V, S> {
    pub(crate) fn new(sql: Sql) -> Self {
        Self {
            sql,
            types: PhantomData,
        }
    }

    /// An expression that is an operator between its operands, such as `a = b`. As
    /// an operand of another operator it gets parentheses.
    pub(crate) fn operation(mut sql: Sql) -> Self {
        sql.mark_as_operation();
        Self::new(sql)
    }

    /// Writes the values of the expression into the SQL text, where they would
    /// be `$n` parameters, Drizzle's `.inlineParams()`. Expressions and
    /// subqueries inside it are included, the rest of the query is not. A
    /// [placeholder](crate::Placeholder) has no value yet, so it stays a parameter.
    ///
    /// Use it where Postgres takes no parameter or needs to see the value:
    ///
    /// - a statement such as `set`, `create view` or `alter table`,
    /// - an expression that is both listed and a group key, because Postgres does
    ///   not see that `left(name, $1)` and `left(name, $2)` are equal,
    /// - the `target_where` of an upsert
    ///   ([`DoUpdate::target_where`](crate::DoUpdate::target_where)).
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     name: String,
    /// }
    ///
    /// let initial = sql!(String, "left({}, {})", users.name, 1).inline_params();
    /// let (sql, params) = select((initial.clone(), count()))
    ///     .from(users)
    ///     .group_by(initial)
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"select left("name", 1), count(*) from "users" group by left("users"."name", 1)"#
    /// );
    /// assert_eq!(params, []);
    ///
    /// let (sql, _) = sql!("set application_name = {}", "it's rct").inline_params().to_sql();
    /// assert_eq!(sql, "set application_name = 'it''s rct'");
    /// ```
    ///
    /// Each value is escaped, so a text from a user stays one text. That holds
    /// only for a `{}` that stands on its own: inside quotes, a comment or a
    /// `$$` body of the template (`'%{}%'`, `/* {} */`), the text can end them
    /// and become SQL.
    ///
    /// Prefer parameters elsewhere. Each new value makes Postgres prepare a new
    /// statement, and the value shows in error messages, which contain the SQL.
    /// Whole numbers from 0 up are bare, so in a list Postgres reads a small
    /// `i64` as an `integer`: cast it in the template, `{}::bigint`.
    pub fn inline_params(mut self) -> Self {
        self.sql.inline_params();
        self
    }

    pub(crate) fn as_sql(&self) -> &Sql {
        &self.sql
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.sql.is_empty()
    }

    /// The expression's SQL, or `None` when it is empty.
    pub(crate) fn into_sql(self) -> Option<Sql> {
        if self.is_empty() {
            None
        } else {
            Some(self.sql)
        }
    }
}

// Written out because a derive would require `V: Clone` and `S: Clone`,
// which the phantom types do not need.
impl<V, S> Clone for Expr<V, S> {
    fn clone(&self) -> Self {
        Self::new(self.sql.clone())
    }
}

impl<V, S> fmt::Debug for Expr<V, S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Expr").field("sql", &self.sql).finish()
    }
}
