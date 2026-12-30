//! [`InsertClauses`], [`UpdateClauses`] and [`DeleteClauses`]: everything a
//! write renders, without its types, so that a write can also be a CTE of
//! another query (see `cte.rs`). `select_clauses.rs` is the same for a select.
//!
//! `to_query` gives what to send to the database. It is the one way to run a
//! write, and refuses one with an empty condition (see `write_condition.rs`).

use crate::cell::RowCells;
use crate::comment::QueryComment;
use crate::cte::WithClause;
use crate::insert_cells::CellRef;
use crate::on_conflict::OnConflict;
use crate::select_clauses::SelectClauses;
use crate::sql::{Query, SqlWriter};
use crate::write_condition::WriteCondition;
use crate::{ColumnInfo, InsertCells, QueryError, Sql, TableInfo};

/// What a write returns.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Returning {
    /// No `returning` clause.
    Nothing,
    /// Every column of the write's tables.
    EveryColumn,
    /// The listed columns and expressions.
    Columns(Sql),
}

impl Returning {
    /// Gives a name to every listed expression that has none, as
    /// [`Sql::name_unnamed_fields`].
    pub(crate) fn name_unnamed_fields(&mut self, names: &[ColumnInfo]) {
        if let Self::Columns(columns) = self {
            columns.name_unnamed_fields(names);
        }
    }

    fn write_sql<'a>(&'a self, writer: &mut SqlWriter<'a>, tables: &[TableInfo]) {
        let columns = match self {
            Self::Nothing => return,
            Self::EveryColumn => None,
            Self::Columns(columns) => Some(columns),
        };
        writer.push_str(" returning ");
        writer.push_column_list(columns, tables);
    }
}

/// Where the rows of an insert come from.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum InsertSource {
    /// One cell per written column, row after row.
    Values(InsertCells),
    /// The rows that a select returns.
    Select(Box<SelectClauses>),
    /// The rows that a query written in `sql!` returns.
    Sql(Sql),
}

impl InsertSource {
    /// Whether the query, or one inside it or in a value, got an empty condition.
    fn has_empty_condition(&self) -> bool {
        match self {
            Self::Values(cells) => cells.has_unfiltered_subquery(),
            Self::Select(select) => select.has_empty_condition(),
            Self::Sql(sql) => sql.has_unfiltered_subquery(),
        }
    }
}

/// The clauses of an insert.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct InsertClauses {
    pub(crate) with: WithClause,
    pub(crate) table: TableInfo,
    /// The columns to write, or `None` for every column of the table.
    pub(crate) columns: Option<Vec<&'static str>>,
    pub(crate) overriding_system_value: bool,
    pub(crate) source: InsertSource,
    pub(crate) on_conflict: Option<OnConflict>,
    pub(crate) returning: Returning,
    pub(crate) comment: QueryComment,
}

impl InsertClauses {
    /// The condition of `do update set .. where`. An insert without `do update`
    /// has none.
    fn set_where(&self) -> Option<&WriteCondition> {
        self.on_conflict.as_ref()?.set_where()
    }

    /// Whether `set_where`, the query that the insert reads, a value, or a CTE
    /// got an empty condition.
    pub(crate) fn has_empty_condition(&self) -> bool {
        self.set_where().is_some_and(WriteCondition::is_empty)
            || self.source.has_empty_condition()
            || self.with.has_empty_condition()
    }

    /// What to send to the database, or `None` when the insert would change
    /// nothing: it has no rows, and no CTE in front of it writes.
    pub(crate) fn to_query(&self) -> Result<Option<Query<'_>>, QueryError> {
        if self.has_empty_condition() {
            return Err(QueryError::EmptyCondition);
        }
        self.with.refuse_unfiltered_write()?;
        if self.has_no_values() && !self.with.has_write() {
            return Ok(None);
        }
        let mut writer = SqlWriter::new();
        self.write_sql(&mut writer);
        writer.into_query().map(Some)
    }

    fn has_no_values(&self) -> bool {
        matches!(&self.source, InsertSource::Values(cells) if cells.is_empty())
    }

    pub(crate) fn write_sql<'a>(&'a self, writer: &mut SqlWriter<'a>) {
        self.with.write_sql(writer);
        writer.push_str("insert into ");
        writer.push_table(self.table.schema, self.table.name);
        // Postgres needs `as` before an insert's alias.
        if let Some(alias) = self.table.alias {
            writer.push_str(" as ");
            writer.push_identifier(alias);
        }
        if self.has_no_values() {
            // `values` needs a row. A select can return none.
            writer.push_str(" select where false");
        } else {
            self.write_columns_and_source(writer);
        }
        if let Some(on_conflict) = &self.on_conflict {
            on_conflict.write_sql(writer);
        }
        self.returning
            .write_sql(writer, core::slice::from_ref(&self.table));
        self.comment.write_sql(writer);
    }

    /// Appends ` ("id", "name") `, and the rows or the query after it.
    fn write_columns_and_source<'a>(&'a self, writer: &mut SqlWriter<'a>) {
        writer.push_str(" (");
        let column_count = match &self.columns {
            Some(names) => {
                writer.push_column_names(names.iter().copied());
                names.len()
            }
            None => {
                writer.push_all_column_names(self.table.columns);
                self.table.columns.len()
            }
        };
        writer.push_str(") ");
        if self.overriding_system_value {
            writer.push_str("overriding system value ");
        }
        match &self.source {
            InsertSource::Values(cells) => write_values(writer, cells, column_count),
            InsertSource::Select(select) => select.write_sql(writer),
            InsertSource::Sql(sql) => writer.push_sql(sql),
        }
    }
}

/// Appends `values ($1, $2), ($3, $4)`, with `width` cells in each row.
fn write_values<'a>(writer: &mut SqlWriter<'a>, cells: &'a InsertCells, width: usize) {
    writer.push_str("values ");
    for (index, cell) in cells.iter().enumerate() {
        if index == 0 {
            writer.push_str("(");
        } else if index % width == 0 {
            writer.push_str("), (");
        } else {
            writer.push_str(", ");
        }
        match cell {
            CellRef::Cell(cell) => writer.push_cell(cell),
            CellRef::Text(text) => writer.push_text_param(text),
        }
    }
    writer.push_str(")");
}

/// The clauses of an update.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct UpdateClauses {
    pub(crate) with: WithClause,
    pub(crate) table: TableInfo,
    pub(crate) set: RowCells,
    /// The `from` clause with its joins, starting with a space, or empty.
    pub(crate) from: Sql,
    /// Also empty when a CTE, or a subquery in `from` or `set`, got an empty
    /// condition.
    pub(crate) where_: WriteCondition,
    /// The updated table and the tables of `from`, which `returning` reads.
    pub(crate) tables: &'static [TableInfo],
    pub(crate) returning: Returning,
    pub(crate) comment: QueryComment,
}

impl UpdateClauses {
    /// Fills the columns with an update function that no `set` wrote. Call it
    /// when no further `set` can follow, so that no function runs in vain.
    pub(crate) fn fill_unset_columns(&mut self) {
        self.set.fill_for_update();
        if self.set.has_unfiltered_subquery() {
            self.where_ = WriteCondition::Empty;
        }
    }

    /// What to send to the database.
    pub(crate) fn to_query(&self) -> Result<Query<'_>, QueryError> {
        if self.where_.is_empty() {
            return Err(QueryError::EmptyCondition);
        }
        let mut writer = SqlWriter::new();
        self.write_sql(&mut writer);
        writer.into_query()
    }

    pub(crate) fn write_sql<'a>(&'a self, writer: &mut SqlWriter<'a>) {
        self.with.write_sql(writer);
        writer.push_str("update ");
        writer.push_table_ref(&self.table);
        writer.push_str(" set ");
        writer.push_assignments(self.set.assignments());
        writer.push_sql(&self.from);
        self.where_.write_sql(writer);
        self.returning.write_sql(writer, self.tables);
        self.comment.write_sql(writer);
    }
}

/// The clauses of a delete.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DeleteClauses {
    pub(crate) with: WithClause,
    pub(crate) table: TableInfo,
    /// Also empty when a CTE got an empty condition.
    pub(crate) where_: WriteCondition,
    pub(crate) returning: Returning,
    pub(crate) comment: QueryComment,
}

impl DeleteClauses {
    /// What to send to the database.
    pub(crate) fn to_query(&self) -> Result<Query<'_>, QueryError> {
        if self.where_.is_empty() {
            return Err(QueryError::EmptyCondition);
        }
        let mut writer = SqlWriter::new();
        self.write_sql(&mut writer);
        writer.into_query()
    }

    pub(crate) fn write_sql<'a>(&'a self, writer: &mut SqlWriter<'a>) {
        self.with.write_sql(writer);
        writer.push_str("delete from ");
        writer.push_table_ref(&self.table);
        self.where_.write_sql(writer);
        self.returning
            .write_sql(writer, core::slice::from_ref(&self.table));
        self.comment.write_sql(writer);
    }
}
