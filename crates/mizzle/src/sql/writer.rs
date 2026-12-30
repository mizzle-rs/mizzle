//! [`SqlWriter`]: renders [`Sql`] pieces into the text and the parameters of a
//! query.
//!
//! One writer walks the pieces of a query once, appends to one `String`, and
//! numbers the parameters in the order it meets them, as Drizzle's
//! `buildQueryFromSourceParams` does.

use super::{Chunk, Sql, has_word};
use crate::literal::push_literal;
use crate::query_error::MAX_PARAMETERS;
use crate::{Cell, ColumnInfo, ParamRef, QueryError, TableInfo, Value};

/// A rendered query, either to send now or to keep for later runs (see
/// `prepared.rs`).
#[derive(Debug)]
pub(crate) struct Query<'a> {
    sql: String,
    params: Vec<ParamRef<'a>>,
}

impl<'a> Query<'a> {
    /// The SQL text and the parameters, to send to the database now. Refuses a
    /// placeholder, because only a prepared query gets a value for it.
    pub(crate) fn ready_to_send(self) -> Result<(String, Vec<ParamRef<'a>>), QueryError> {
        for param in &self.params {
            if let ParamRef::Value(Value::Placeholder(placeholder)) = param {
                return Err(placeholder.missing_value());
            }
        }
        Ok((self.sql, self.params))
    }

    /// The SQL text and owned copies of the parameters.
    pub(crate) fn into_owned(self) -> (String, Vec<Value>) {
        let params = self.params.into_iter().map(ParamRef::to_value).collect();
        (self.sql, params)
    }
}

/// Renders SQL pieces into one string and collects the parameters they
/// reference, numbering them `$1`, `$2`, .. in order.
pub(crate) struct SqlWriter<'a> {
    sql: String,
    params: Vec<ParamRef<'a>>,
    /// Whether values are written into the SQL text, as in a subquery whose
    /// parameters are inlined.
    inline_params: bool,
    /// Whether a subquery is written, in which a name alone can be a column of the query
    /// around it.
    in_subquery: bool,
    /// Whether a condition got an empty list where it needs a value.
    has_empty_array: bool,
}

impl<'a> SqlWriter<'a> {
    pub(crate) fn new() -> Self {
        Self {
            sql: String::with_capacity(256),
            params: Vec::new(),
            inline_params: false,
            in_subquery: false,
            has_empty_array: false,
        }
    }

    /// A writer that writes every value into the SQL text.
    pub(crate) fn without_params() -> Self {
        Self {
            inline_params: true,
            ..Self::new()
        }
    }

    /// Appends SQL text as is.
    pub(crate) fn push_str(&mut self, text: &str) {
        self.sql.push_str(text);
    }

    /// Appends a quoted identifier: `"name"`, with inner `"` doubled.
    pub(crate) fn push_identifier(&mut self, name: &str) {
        self.sql.push('"');
        if name.contains('"') {
            self.sql.push_str(&name.replace('"', "\"\""));
        } else {
            self.sql.push_str(name);
        }
        self.sql.push('"');
    }

    /// Appends a table name, schema-qualified when it has a schema.
    pub(crate) fn push_table(&mut self, schema: Option<&str>, table: &str) {
        if let Some(schema) = schema {
            self.push_identifier(schema);
            self.sql.push('.');
        }
        self.push_identifier(table);
    }

    /// Appends a table as FROM, joins, `update` and `delete` name it:
    /// `"schema"."name"`, followed by ` "alias"` for an
    /// [alias](crate::Alias), as Drizzle's `aliasedTableSQL` does
    /// (`alias.ts:336`).
    pub(crate) fn push_table_ref(&mut self, table: &TableInfo) {
        self.push_table(table.schema, table.name);
        if let Some(alias) = table.alias {
            self.sql.push(' ');
            self.push_identifier(alias);
        }
    }

    /// Appends column names, unqualified and comma-separated: `"id", "name"`.
    pub(crate) fn push_column_names<'n>(&mut self, names: impl IntoIterator<Item = &'n str>) {
        for (index, name) in names.into_iter().enumerate() {
            if index > 0 {
                self.sql.push_str(", ");
            }
            self.push_identifier(name);
        }
    }

    /// Appends every column name of a table, as [`push_column_names`](Self::push_column_names).
    pub(crate) fn push_all_column_names(&mut self, columns: &[ColumnInfo]) {
        self.push_column_names(columns.iter().map(|column| column.name));
    }

    /// Appends the columns that a query over `tables` returns: the listed ones,
    /// or every column of every table. Drizzle qualifies them only when the
    /// query has more than one table (`dialect.ts:269`). Here a subquery does it
    /// too. If its table lacked the column, Postgres would read the one of an outer
    /// table, without an error.
    pub(crate) fn push_column_list(&mut self, columns: Option<&'a Sql>, tables: &[TableInfo]) {
        match (columns, tables) {
            _ if self.in_subquery => self.push_qualified_column_list(columns, tables),
            (Some(columns), [table]) => self.push_unqualified_fields(columns, table),
            (None, [table]) => self.push_all_column_names(table.columns),
            _ => self.push_qualified_column_list(columns, tables),
        }
    }

    /// Like [`push_column_list`](Self::push_column_list), with every column
    /// qualified, whatever the number of tables.
    pub(crate) fn push_qualified_column_list(
        &mut self,
        columns: Option<&'a Sql>,
        tables: &[TableInfo],
    ) {
        match columns {
            Some(columns) => self.push_sql(columns),
            None => self.push_qualified_column_names(tables),
        }
    }

    /// Appends every column of every table, qualified and comma-separated:
    /// `"users"."id", "cities"."id"`.
    fn push_qualified_column_names(&mut self, tables: &[TableInfo]) {
        for (table_index, table) in tables.iter().enumerate() {
            let (schema, name) = table.qualifier();
            for (column_index, column) in table.columns.iter().enumerate() {
                if table_index > 0 || column_index > 0 {
                    self.sql.push_str(", ");
                }
                self.push_table(schema, name);
                self.sql.push('.');
                self.push_identifier(column.name);
            }
        }
    }

    /// Appends the next `$n` and records `value` as parameter `n`, or appends
    /// `value` as a literal where parameters are inlined. A
    /// [placeholder](crate::Placeholder) has no value yet, so it is always a
    /// parameter, as in Drizzle (`sql.ts:251`).
    pub(crate) fn push_param(&mut self, value: &'a Value) {
        if self.inline_params && !matches!(value, Value::Placeholder(_)) {
            push_literal(&mut self.sql, value);
            return;
        }
        self.push_numbered(value.into());
    }

    /// As [`push_param`](Self::push_param), for a text without a [`Value`].
    pub(crate) fn push_text_param(&mut self, text: &'a str) {
        if self.inline_params {
            push_literal(&mut self.sql, &Value::Text(text.to_owned()));
            return;
        }
        self.push_numbered(text.into());
    }

    fn push_numbered(&mut self, param: ParamRef<'a>) {
        self.params.push(param);
        self.sql.push('$');
        push_number(&mut self.sql, self.params.len());
    }

    /// Appends a `set` list, `"name" = $1, "age" = $2`, as Drizzle's
    /// `buildUpdateSet` renders it.
    pub(crate) fn push_assignments<'n>(
        &mut self,
        assignments: impl IntoIterator<Item = (&'n str, &'a Cell)>,
    ) {
        for (index, (name, cell)) in assignments.into_iter().enumerate() {
            if index > 0 {
                self.sql.push_str(", ");
            }
            self.push_identifier(name);
            self.sql.push_str(" = ");
            self.push_cell(cell);
        }
    }

    /// Appends a value written to a column: `$n`, its SQL, or `default`.
    pub(crate) fn push_cell(&mut self, cell: &'a Cell) {
        match cell {
            Cell::Default => self.push_str("default"),
            Cell::Value(value) => self.push_param(value),
            Cell::Sql(sql) => self.push_sql(sql),
        }
    }

    /// Appends a piece of SQL.
    pub(crate) fn push_sql(&mut self, sql: &'a Sql) {
        self.push_chunks(&sql.chunks, None);
    }

    /// Appends a column list with the columns of `table` unqualified, `"name"`,
    /// as Drizzle renders the list of a query with one table (`dialect.ts:334`).
    ///
    /// A name alone can be a column of the table that a subquery reads. So the
    /// columns of an outer query stay qualified, and unlike in Drizzle also every
    /// column in a field with a subquery written by hand (decision #176).
    fn push_unqualified_fields(&mut self, list: &'a Sql, table: &TableInfo) {
        for (index, field) in list.fields().enumerate() {
            if index > 0 {
                self.push_str(", ");
            }
            let has_subquery = has_word(field, &["select"]);
            self.push_chunks(field, (!has_subquery).then(|| table.qualifier()));
        }
    }

    /// Appends the chunks, with the columns of the table `unqualified`, given
    /// as schema and name, as their name alone.
    fn push_chunks(&mut self, chunks: &'a [Chunk], unqualified: Option<(Option<&str>, &str)>) {
        for chunk in chunks {
            match chunk {
                Chunk::Text(text) => {
                    // Two pieces of `sql!`, `-` and `-1`, would become the comment `--1`.
                    if self.sql.ends_with('-') && text.starts_with('-') {
                        self.push_str(" ");
                    }
                    self.push_str(text);
                }
                Chunk::Identifier(name) => self.push_identifier(name),
                Chunk::QueryName(name) => self.push_identifier(name),
                Chunk::FieldName(name) => {
                    self.push_str(" as ");
                    self.push_identifier(name);
                }
                Chunk::FieldSeparator => self.push_str(", "),
                Chunk::Column {
                    schema,
                    table,
                    name,
                } => {
                    if unqualified != Some((*schema, *table)) {
                        self.push_table(*schema, table);
                        self.sql.push('.');
                    }
                    self.push_identifier(name);
                }
                Chunk::Table(table) => self.push_table_ref(table),
                Chunk::TableName(table) => {
                    let (schema, name) = table.qualifier();
                    self.push_table(schema, name);
                }
                Chunk::Param(value) => self.push_param(value),
                Chunk::Literal(value) => push_literal(&mut self.sql, value),
                Chunk::EmptyArray => self.has_empty_array = true,
                Chunk::Subquery {
                    clauses,
                    inline_params,
                } => {
                    let (inline_outside, in_subquery) = (self.inline_params, self.in_subquery);
                    self.inline_params = inline_outside || *inline_params;
                    self.in_subquery = true;
                    self.sql.push('(');
                    clauses.write_sql(self);
                    self.sql.push(')');
                    self.inline_params = inline_outside;
                    self.in_subquery = in_subquery;
                }
            }
        }
    }

    /// The SQL text and owned copies of the parameters, for `to_sql`.
    pub(crate) fn into_owned(self) -> (String, Vec<Value>) {
        self.query().into_owned()
    }

    /// The query to run, with parameters borrowed from the rendered pieces.
    ///
    /// Refuses a query with an empty list or with too many parameters. Every query
    /// passes here before it runs, so the checks need no copy in each builder.
    pub(crate) fn into_query(self) -> Result<Query<'a>, QueryError> {
        if self.has_empty_array {
            return Err(QueryError::EmptyArray);
        }
        let count = self.params.len();
        if count > MAX_PARAMETERS {
            return Err(QueryError::TooManyParameters { count });
        }
        Ok(self.query())
    }

    fn query(self) -> Query<'a> {
        Query {
            sql: self.sql,
            params: self.params,
        }
    }
}

/// `00` to `99`.
const TWO_DIGITS: &str = "\
    0001020304050607080910111213141516171819\
    2021222324252627282930313233343536373839\
    4041424344454647484950515253545556575859\
    6061626364656667686970717273747576777879\
    8081828384858687888990919293949596979899";

/// Appends `number` in decimal, two digits at a time. An insert of many rows
/// numbers thousands of parameters, and `write!` takes more than twice as long
/// for each.
fn push_number(sql: &mut String, number: usize) {
    if number < 10 {
        sql.push(char::from(b'0' + number as u8));
        return;
    }
    if number >= 100 {
        push_number(sql, number / 100);
    }
    let start = number % 100 * 2;
    sql.push_str(&TWO_DIGITS[start..start + 2]);
}
