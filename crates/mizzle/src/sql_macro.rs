//! The [`sql!`](crate::sql!) escape hatch, Drizzle's `` sql`...` ``
//! template: SQL text from a string literal, with `{}` placeholders for
//! values, columns and nested expressions.
//!
//! The macro checks the template while compiling ([`check_template`]), and
//! [`Template`] splits it into text pieces at run time. Every piece is a
//! slice of the literal, so it stays `&'static str` and no runtime string
//! can become SQL text (decision #27).

use core::marker::PhantomData;

use crate::type_rules::SqlArg;
use crate::{Expr, Sql};

/// Builds an [`Expr`] from SQL text with `{}` placeholders, as Drizzle's
/// `` sql`...` `` template does.
///
/// Each argument fills the next `{}`: a value becomes a `$n` parameter, a
/// column renders qualified (`"users"."name"`) and must belong to a table in
/// the query's FROM clause, a table renders as its name (`"users"`), a
/// [subquery](crate::Subquery) as it stands in FROM (`(select ..) "totals"`),
/// and an [`Expr`] (another `sql!`, a condition) renders in place. Write a
/// literal brace as `{{` or `}}`, as in `format!`.
///
/// In the column list of a query with one table, a column renders without the
/// table (`"name"`), as Drizzle does. A field whose text has the word `select`
/// keeps it, so that a subquery in it can compare with a column of the row:
/// `sql!(i64, "(select count(*) from orders where user_id = {})", users.id)`.
///
/// The text gets no parentheses, neither inside another `sql!` nor as the operand
/// of a condition such as [`is_null`](crate::is_null). Write them in the template
/// where the order of operators matters:
/// `is_null(sql!(bool, "({} or {})", users.active, users.invited))`.
///
/// An [alias](crate::Alias) of a table renders as the name of the alias, so
/// introduce it after the table: `sql!("select 1 from {} {}", users, customers)`.
///
/// The template must be a string literal, so a runtime string can be a
/// parameter, a quoted name with [`identifier`](crate::identifier()), or a
/// quoted text with [`inline_params`](Expr::inline_params), but never other SQL
/// text. A template whose `{}` count differs from its arguments, or with a lone
/// brace, does not compile.
///
/// `sql!(..)` yields an `Expr<V, S>` whose type `V` is inferred from where it
/// is used: `bool` in `where_`, the column's type on the right of a
/// comparison. `sql!(Type, ..)` names the type, as Drizzle's
/// `` sql<Type>`...` `` does. In a [column list](crate::ColumnList) and in
/// [`order_by`](crate::Select::order_by) nothing else gives the type, so
/// name it there.
///
/// Postgres infers a parameter's type from the SQL around it, and the value
/// must match it: in `{} - 25` it reads `integer`, so an `i64` argument
/// fails to bind. Cast it in the template, `{}::bigint - 25`.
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
/// let (sql, params) = select(())
///     .from(users)
///     .where_(and([
///         sql!("{} ilike {}", users.name, "j%"),
///         lt(users.id, sql!(i32, "length({})", users.name)),
///     ]))
///     .to_sql();
/// assert_eq!(
///     sql,
///     r#"select "id", "name" from "users" where (("users"."name" ilike $1) and ("users"."id" < length("users"."name")))"#
/// );
/// assert_eq!(params, [Value::Text("j%".to_owned())]);
/// ```
#[macro_export]
macro_rules! sql {
    ($template:literal $(, $argument:expr)* $(,)?) => {
        $crate::__private::Template::new({
            const TEMPLATE: &str = $template;
            const _: () = $crate::__private::check_template(
                TEMPLATE,
                <[&str]>::len(&[$(stringify!($argument)),*]),
            );
            TEMPLATE
        })
        $(.argument($argument))*
        .finish()
    };
    ($type:ty, $template:literal $(, $argument:expr)* $(,)?) => {{
        // `__`, because a caller's table can be the constant `expr`, and then `let expr`
        // is a comparison with it.
        let __expr: $crate::Expr<$type, _> = $crate::sql!($template $(, $argument)*);
        __expr
    }};
    ($($other:tt)*) => {
        ::core::compile_error!(
            "`sql!` takes a string literal, then one argument per `{}`: \
             `sql!(\"length({}) > {}\", users.name, 3)`, or `sql!(i32, \"length({})\", users.name)` \
             to name the type. A runtime string can be an argument, never the template."
        )
    };
}

/// Fails the build when `template` has a lone brace, or a number of `{}`
/// other than `arguments`. Called by [`sql!`](crate::sql!) in a constant.
#[doc(hidden)]
pub const fn check_template(template: &str, arguments: usize) {
    let placeholders = count_placeholders(template);
    assert!(
        placeholders.is_some(),
        "a brace in a `sql!` template must be doubled, `{{{{` or `}}}}`, unless it is a `{{}}` placeholder"
    );
    assert!(
        matches!(placeholders, Some(count) if count == arguments),
        "a `sql!` template needs one argument per `{{}}`"
    );
}

/// The number of `{}` in `template`, or `None` if it has a brace that is
/// neither part of `{}` nor doubled.
const fn count_placeholders(template: &str) -> Option<usize> {
    let bytes = template.as_bytes();
    let mut count = 0;
    let mut index = 0;
    while index < bytes.len() {
        let next = if index + 1 < bytes.len() {
            bytes[index + 1]
        } else {
            0
        };
        match (bytes[index], next) {
            (b'{', b'}') => {
                count += 1;
                index += 2;
            }
            (b'{', b'{') | (b'}', b'}') => index += 2,
            (b'{' | b'}', _) => return None,
            _ => index += 1,
        }
    }
    Some(count)
}

/// A `sql!` template being filled, one argument per `{}`.
#[doc(hidden)]
#[must_use = "call `finish` to get the expression"]
pub struct Template<S> {
    /// Whether the text can have a `--` comment, which goes on to the end of its line.
    has_line_comment: bool,
    rest: &'static str,
    sql: Sql,
    scope: PhantomData<fn() -> S>,
}

impl<S> Template<S> {
    /// Starts a template that [`check_template`] has accepted.
    pub fn new(template: &'static str) -> Self {
        Self {
            has_line_comment: template.contains("--"),
            rest: template,
            sql: Sql::default(),
            scope: PhantomData,
        }
    }

    /// Appends the text up to the next `{}`, then `argument` in its place.
    pub fn argument<I>(mut self, argument: impl SqlArg<S, I>) -> Self {
        self.push_text_until_placeholder();
        argument.append_to(&mut self.sql);
        self
    }

    /// Appends the text after the last `{}` and returns the expression.
    pub fn finish<V>(mut self) -> Expr<V, S> {
        self.push_text_until_placeholder();
        if self.has_line_comment {
            // Otherwise the comment would swallow what follows, such as a `where`.
            self.push_text("\n");
        }
        Expr::new(self.sql)
    }

    /// Appends the text up to the next `{}` (or to the end) and skips the
    /// `{}`. A doubled brace renders as one.
    fn push_text_until_placeholder(&mut self) {
        while let Some(index) = self.rest.find(['{', '}']) {
            let (text, braces) = self.rest.split_at(index);
            self.push_text(text);
            // `braces` starts with `{}`, `{{` or `}}`: `check_template`
            // rejected every other brace.
            self.rest = braces.get(2..).unwrap_or("");
            if braces.starts_with("{}") {
                return;
            }
            self.push_text(braces.get(..1).unwrap_or(""));
        }
        let text = self.rest;
        self.rest = "";
        self.push_text(text);
    }

    /// Appends `text`, except an empty one, so `sql!("")` stays empty.
    fn push_text(&mut self, text: &'static str) {
        if !text.is_empty() {
            self.sql.push_text(text);
        }
    }
}
