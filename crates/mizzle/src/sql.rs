//! [`Sql`]: a piece of SQL made of text, columns and parameters.
//!
//! Conditions and builders collect [`Sql`] pieces. Nothing is rendered until
//! the query is: then one [`SqlWriter`] walks the pieces.

mod column_list;
mod writer;

use core::mem;
use std::borrow::Cow;

use crate::select_clauses::SelectClauses;
use crate::{Column, Table, TableInfo, Value};

pub(crate) use writer::{Query, SqlWriter};

/// A piece of SQL with its parameters, such as the body of a condition.
///
/// Conditions ([`eq`](crate::eq), [`and`](crate::and), ..), the order
/// functions ([`asc`](crate::asc), [`desc`](crate::desc)) and
/// [`sql!`](crate::sql!) build these. Build one yourself to implement
/// [`Operand`](crate::type_rules::Operand) for a type of your own.
///
/// SQL text goes in only as `&'static str`, so a runtime string can become
/// a parameter, a quoted name ([`identifier`](crate::identifier())) or a quoted
/// text ([`inline_params`](crate::Expr::inline_params)), but never other SQL text.
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::type_rules::Operand;
/// use mizzle::Sql;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     name: String,
/// }
///
/// /// A name compared without case: `lower($1)`.
/// struct Lower(&'static str);
///
/// impl<S> Operand<String, S, Lower> for Lower {
///     fn append_to(self, sql: &mut Sql) {
///         sql.push_text("lower(");
///         sql.push_param(Value::Text(self.0.to_owned()));
///         sql.push_text(")");
///     }
/// }
///
/// let (sql, _) = select(()).from(users).where_(eq(users.name, Lower("JOHN"))).to_sql();
/// assert_eq!(sql, r#"select "name" from "users" where "users"."name" = lower($1)"#);
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sql {
    chunks: Vec<Chunk>,
    /// Whether the piece is an operator between its operands, such as `a = b`,
    /// with no parentheses around it. See [`into_operand`](Self::into_operand).
    is_bare_operation: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum Chunk {
    Text(&'static str),
    /// A quoted name on its own, such as the column in `excluded."name"`.
    Identifier(Cow<'static, str>),
    /// The name of a listed field: ` as "name"`.
    FieldName(&'static str),
    /// The `, ` between two fields of a column list.
    FieldSeparator,
    Column {
        schema: Option<&'static str>,
        table: &'static str,
        name: &'static str,
    },
    /// A table in FROM or a join, with its alias if it has one.
    Table(TableInfo),
    /// A table by its name alone, or by its alias if it has one.
    TableName(TableInfo),
    /// The name of a subquery in FROM, or of a CTE that the query reads.
    QueryName(&'static str),
    Param(Value),
    /// A value written into the SQL text.
    Literal(Value),
    /// The place of an empty list that an array operator got. It renders as
    /// nothing, so Postgres rejects the text too.
    EmptyArray,
    /// A select query, rendered in parentheses.
    Subquery {
        clauses: Box<SelectClauses>,
        /// Whether its values are written into the SQL text.
        inline_params: bool,
    },
}

impl Sql {
    /// Appends SQL text as is. It is never escaped, which is why it must be
    /// `&'static str`: write it in the source, not from user input.
    pub fn push_text(&mut self, text: &'static str) {
        self.chunks.push(Chunk::Text(text));
    }

    /// Appends a column, rendered qualified: `"schema"."table"."column"`,
    /// or `"alias"."column"` for a column of an [alias](crate::Alias).
    ///
    /// It does not check that the column's table is in the query: a caller
    /// that takes a column requires `T: InScope<S, I>` itself.
    pub fn push_column<T: Table, V, K>(&mut self, column: Column<T, V, K>) {
        let (schema, table) = TableInfo::of::<T>().qualifier();
        self.chunks.push(Chunk::Column {
            schema,
            table,
            name: column.name(),
        });
    }

    /// Appends the name that qualifies the columns of `table`:
    /// `"schema"."name"`, or `"alias"`.
    pub(crate) fn push_table_name(&mut self, table: TableInfo) {
        self.chunks.push(Chunk::TableName(table));
    }

    /// Appends a table as FROM and joins name it, as
    /// [`SqlWriter::push_table_ref`] renders it.
    pub(crate) fn push_table_ref(&mut self, table: TableInfo) {
        self.chunks.push(Chunk::Table(table));
    }

    /// Appends the name of `T`, a subquery in FROM or a CTE that the query
    /// reads.
    pub(crate) fn push_query_name<T: Table>(&mut self) {
        let (_, name) = TableInfo::of::<T>().qualifier();
        self.chunks.push(Chunk::QueryName(name));
    }

    /// Appends a quoted name, `"name"`, with no table before it.
    pub(crate) fn push_identifier(&mut self, name: impl Into<Cow<'static, str>>) {
        self.chunks.push(Chunk::Identifier(name.into()));
    }

    /// Leaves only the name of each column, without its table, as Drizzle's
    /// `unqualifyColumns` does (`sql.ts:1040`).
    pub(crate) fn unqualify_columns(&mut self) {
        for chunk in &mut self.chunks {
            if let Chunk::Column { name, .. } = *chunk {
                *chunk = Chunk::Identifier(Cow::Borrowed(name));
            }
        }
    }

    /// Appends a parameter, rendered as the next `$n`.
    pub fn push_param(&mut self, value: Value) {
        self.chunks.push(Chunk::Param(value));
    }

    /// Marks the place of an empty list, which makes running the query
    /// [`QueryError::EmptyArray`].
    pub(crate) fn push_empty_array(&mut self) {
        self.chunks.push(Chunk::EmptyArray);
    }

    /// Appends a select query in parentheses, as Drizzle nests one
    /// (`sql.ts:370`).
    pub(crate) fn push_subquery(&mut self, clauses: SelectClauses) {
        self.chunks.push(Chunk::Subquery {
            clauses: Box::new(clauses),
            inline_params: false,
        });
    }

    /// Turns every parameter of the piece, also those in its subqueries, into a
    /// literal. A placeholder stays a parameter.
    pub(crate) fn inline_params(&mut self) {
        for chunk in &mut self.chunks {
            match chunk {
                Chunk::Param(Value::Placeholder(_)) => {}
                Chunk::Param(value) => {
                    *chunk = Chunk::Literal(mem::replace(value, Value::Null));
                }
                Chunk::Subquery { inline_params, .. } => *inline_params = true,
                _ => {}
            }
        }
    }

    /// Marks the piece as an operator between its operands, which needs
    /// parentheses where it is an operand itself.
    pub(crate) fn mark_as_operation(&mut self) {
        self.is_bare_operation = true;
    }

    /// The piece as one operand of an operator: in parentheses when Postgres could
    /// split it, as in `(a = b) is null` (decision #177).
    ///
    /// The text of a `sql!` is the caller's and stays as it is, unless it starts
    /// with `not {}`, which nearly every operator would split.
    pub(crate) fn into_operand(self) -> Self {
        let starts_with_not = matches!(self.chunks.first(), Some(Chunk::Text("not ")));
        if self.is_bare_operation || starts_with_not {
            self.in_parentheses()
        } else {
            self
        }
    }

    pub(crate) fn in_parentheses(self) -> Self {
        let mut sql = Self::default();
        sql.push_text("(");
        sql.append(self);
        sql.push_text(")");
        sql
    }

    /// Appends all of `other`.
    pub fn append(&mut self, other: Sql) {
        self.chunks.extend(other.chunks);
    }

    /// Appends `item` to a comma-separated list, or nothing when `item` is
    /// empty.
    pub(crate) fn append_list_item(&mut self, item: Sql) {
        if item.is_empty() {
            return;
        }
        if !self.is_empty() {
            self.push_text(", ");
        }
        self.append(item);
    }

    /// Whether the piece contains the name of a subquery in FROM or of a CTE.
    pub(crate) fn reads_a_query(&self) -> bool {
        let is_query_name = |chunk: &Chunk| matches!(chunk, Chunk::QueryName(_));
        self.chunks.iter().any(is_query_name)
    }

    /// Whether the piece contains a subquery that got an empty condition, and
    /// so returns more rows than its author may expect.
    pub(crate) fn has_unfiltered_subquery(&self) -> bool {
        self.chunks.iter().any(|chunk| match chunk {
            Chunk::Subquery { clauses, .. } => clauses.has_empty_condition(),
            _ => false,
        })
    }

    /// Whether the SQL text contains a word that makes a query written by hand a
    /// write.
    pub(crate) fn has_write_word(&self) -> bool {
        has_word(&self.chunks, &["insert", "update", "delete", "merge"])
    }

    /// The name of the column that the piece is, or `None` when it is anything
    /// else.
    pub(crate) fn as_column_name(&self) -> Option<&'static str> {
        match self.chunks.as_slice() {
            [Chunk::Column { name, .. }] => Some(name),
            _ => None,
        }
    }

    /// The SQL text with every value as a literal, for a statement of a
    /// migration, because Postgres takes no parameters there.
    pub(crate) fn into_text_without_params(mut self) -> String {
        self.inline_params();
        let mut writer = SqlWriter::new();
        writer.push_sql(&self);
        writer.into_owned().0
    }

    /// Whether the piece renders as nothing.
    pub(crate) fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }
}

/// Whether the SQL text of `chunks` contains one of `words`, in any case. The names
/// of tables and columns do not count, nor do parameters.
fn has_word(chunks: &[Chunk], words: &[&str]) -> bool {
    let is_separator = |c: char| !c.is_alphanumeric() && c != '_';
    chunks.iter().any(|chunk| match chunk {
        Chunk::Text(text) => text
            .split(is_separator)
            .any(|found| words.iter().any(|word| found.eq_ignore_ascii_case(word))),
        _ => false,
    })
}
