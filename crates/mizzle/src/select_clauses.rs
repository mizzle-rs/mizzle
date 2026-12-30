//! [`SelectClauses`]: everything a [`Select`](crate::Select) renders, without
//! its types, so that a select can also be a piece of SQL inside another
//! query (see [`Sql::push_subquery`]).
//!
//! `to_query` gives what to send to the database. It is the one way to run a
//! select, and refuses one after a CTE that writes and got an empty condition.

use crate::comment::QueryComment;
use crate::cte::WithClause;
use crate::distinct::Distinct;
use crate::sql::{Query, SqlWriter};
use crate::{ColumnInfo, QueryError, Sql, TableInfo, Value};

/// The clauses of a select query. The default has none, not even a table.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct SelectClauses {
    /// `(<left>) union (<right>)`, which then stands in place of everything
    /// from `with` to `having`. Only the sort keys, `limit`, `offset` and the
    /// comment of the other fields are used.
    pub(crate) set_operation: Option<Box<SetOperation>>,
    /// The CTEs in front of the query.
    pub(crate) with: WithClause,
    /// The tables in FROM and join order. `from` names them too.
    pub(crate) tables: &'static [TableInfo],
    pub(crate) distinct: Distinct,
    /// The select list, or `None` for every column of `tables`.
    pub(crate) columns: Option<Sql>,
    /// Every list of `with_many`, each starting with a comma: `, array(select ..)`.
    pub(crate) nested_lists: Sql,
    /// What follows `from`: a table or a subquery, and every join clause.
    pub(crate) from: Sql,
    pub(crate) where_: Option<Sql>,
    /// The group keys, separated by `, `.
    pub(crate) group_by: Sql,
    pub(crate) having: Option<Sql>,
    /// Whether a call of `where_` or `having` got an empty condition, which
    /// the clause itself leaves out.
    pub(crate) got_empty_condition: bool,
    /// The sort keys, separated by `, `.
    pub(crate) order_by: Sql,
    pub(crate) limit: Option<Value>,
    pub(crate) offset: Option<Value>,
    /// Every lock clause, each starting with a space: ` for update nowait`.
    pub(crate) locks: Sql,
    pub(crate) comment: QueryComment,
}

impl SelectClauses {
    /// `(self) <operator> (right)` as a query of its own, without a sort order
    /// or a limit. `operator` has a space on each side: ` union all `.
    pub(crate) fn combine(self, operator: &'static str, right: Self) -> Self {
        let operation = SetOperation {
            left: self,
            operator,
            right,
        };
        Self {
            set_operation: Some(Box::new(operation)),
            ..Self::default()
        }
    }

    /// Whether this query, a side of its set operator, one of its CTEs, or a
    /// subquery in any of its clauses got an empty condition.
    pub(crate) fn has_empty_condition(&self) -> bool {
        if let Some(operation) = &self.set_operation {
            return operation.left.has_empty_condition() || operation.right.has_empty_condition();
        }
        let clauses = [
            self.distinct.keys(),
            self.columns.as_ref(),
            Some(&self.nested_lists),
            Some(&self.from),
            self.where_.as_ref(),
            Some(&self.group_by),
            self.having.as_ref(),
            Some(&self.order_by),
        ];
        self.got_empty_condition
            || self.with.has_empty_condition()
            || clauses
                .into_iter()
                .flatten()
                .any(Sql::has_unfiltered_subquery)
    }

    /// What to send to the database.
    pub(crate) fn to_query(&self) -> Result<Query<'_>, QueryError> {
        self.with.refuse_unfiltered_write()?;
        let mut writer = SqlWriter::new();
        self.write_sql(&mut writer);
        writer.into_query()
    }

    /// The query with every value as a literal, for a view, which has no parameters.
    pub(crate) fn to_text_without_params(&self) -> String {
        let mut writer = SqlWriter::without_params();
        self.write_sql(&mut writer);
        writer.into_owned().0
    }

    /// The names of the columns that the query returns. An expression without a name has
    /// none, see [`name_unnamed_fields`](Self::name_unnamed_fields).
    pub(crate) fn column_names(&self) -> Vec<&'static str> {
        if let Some(operation) = &self.set_operation {
            return operation.left.column_names();
        }
        match &self.columns {
            Some(list) => list.field_names(),
            None => (self.tables.iter())
                .flat_map(|table| table.columns)
                .map(|column| column.name)
                .collect(),
        }
    }

    /// Gives each listed expression without a name the one of its place in
    /// `columns`. Postgres names combined rows after the first side.
    pub(crate) fn name_unnamed_fields(&mut self, columns: &[ColumnInfo]) {
        if let Some(operation) = &mut self.set_operation {
            operation.left.name_unnamed_fields(columns);
        } else if let Some(list) = &mut self.columns {
            list.name_unnamed_fields(columns);
        }
    }

    /// Makes each row one value of the type `record`, `row("id", "name")`, for a
    /// list of rows in another query.
    pub(crate) fn return_records(&mut self) {
        let mut fields = (self.columns.take()).unwrap_or_else(|| Sql::every_column_of(self.tables));
        fields.cast_enums_to_text(self.tables);

        let mut record = Sql::default();
        record.push_text("row(");
        record.append(fields);
        record.push_text(")");
        self.columns = Some(record);
    }

    /// Appends the select list. Drizzle qualifies the columns only when the
    /// query has a join (`dialect.ts:269`). Here they are qualified after a
    /// subquery or a CTE too: when that has no column of the name, the name on
    /// its own would mean a column of the query around this one.
    fn write_columns<'a>(&'a self, writer: &mut SqlWriter<'a>) {
        let columns = self.columns.as_ref();
        if self.from.reads_a_query() {
            writer.push_qualified_column_list(columns, self.tables);
        } else {
            writer.push_column_list(columns, self.tables);
        }
    }

    pub(crate) fn write_sql<'a>(&'a self, writer: &mut SqlWriter<'a>) {
        match &self.set_operation {
            Some(operation) => operation.write_sql(writer),
            None => self.write_with_to_having(writer),
        }
        if !self.order_by.is_empty() {
            writer.push_str(" order by ");
            writer.push_sql(&self.order_by);
        }
        if let Some(limit) = &self.limit {
            writer.push_str(" limit ");
            writer.push_param(limit);
        }
        if let Some(offset) = &self.offset {
            writer.push_str(" offset ");
            writer.push_param(offset);
        }
        writer.push_sql(&self.locks);
        self.comment.write_sql(writer);
    }

    fn write_with_to_having<'a>(&'a self, writer: &mut SqlWriter<'a>) {
        self.with.write_sql(writer);
        writer.push_str("select ");
        self.distinct.write_sql(writer);
        self.write_columns(writer);
        writer.push_sql(&self.nested_lists);
        writer.push_str(" from ");
        writer.push_sql(&self.from);
        if let Some(condition) = &self.where_ {
            writer.push_str(" where ");
            writer.push_sql(condition);
        }
        if !self.group_by.is_empty() {
            writer.push_str(" group by ");
            writer.push_sql(&self.group_by);
        }
        if let Some(condition) = &self.having {
            writer.push_str(" having ");
            writer.push_sql(condition);
        }
    }
}

/// Two selects with a set operator between them.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SetOperation {
    left: SelectClauses,
    operator: &'static str,
    right: SelectClauses,
}

impl SetOperation {
    /// Appends `(<left>) union (<right>)`, as Drizzle's
    /// `buildSetOperationQuery` does (`dialect.ts:589`).
    fn write_sql<'a>(&'a self, writer: &mut SqlWriter<'a>) {
        writer.push_str("(");
        self.left.write_sql(writer);
        writer.push_str(")");
        writer.push_str(self.operator);
        writer.push_str("(");
        self.right.write_sql(writer);
        writer.push_str(")");
    }
}
