//! A column list as one piece of [`Sql`]. A [`Chunk::FieldSeparator`] stands between
//! two fields, also between those of a group, so that a query can still change each
//! field on its own.

use super::{Chunk, Sql};
use crate::{ColumnInfo, SqlType, TableInfo};

impl Sql {
    /// A column list with every column of every table, in order.
    pub(crate) fn every_column_of(tables: &[TableInfo]) -> Self {
        let mut sql = Self::default();
        for table in tables {
            let (schema, table_name) = table.qualifier();
            for column in table.columns {
                if !sql.is_empty() {
                    sql.push_field_separator();
                }
                sql.chunks.push(Chunk::Column {
                    schema,
                    table: table_name,
                    name: column.name,
                });
            }
        }
        sql
    }

    /// Appends the `, ` before the next field.
    pub(crate) fn push_field_separator(&mut self) {
        self.chunks.push(Chunk::FieldSeparator);
    }

    /// Names the field that was just appended: ` as "name"`.
    pub(crate) fn push_field_name(&mut self, name: &'static str) {
        self.chunks.push(Chunk::FieldName(name));
    }

    /// The name of every field that has one.
    pub(crate) fn field_names(&self) -> Vec<&'static str> {
        self.fields().filter_map(field_name).collect()
    }

    /// Gives a name to every field that has none, such as `count(*)`: the name of
    /// the column at its place in `columns`.
    pub(crate) fn name_unnamed_fields(&mut self, columns: &[ColumnInfo]) {
        let mut columns = columns.iter();
        self.extend_fields(|field| {
            let column = columns.next()?;
            let has_name = field_name(field).is_some();
            (!has_name).then_some(Chunk::FieldName(column.name))
        });
    }

    /// Casts every field that is a column of an enum to `text`, or `text[]` for an
    /// array of an enum. `tables` are the tables of the columns. An expression stays
    /// as it is, because it can need the enum itself.
    pub(crate) fn cast_enums_to_text(&mut self, tables: &[TableInfo]) {
        self.extend_fields(|field| {
            let enum_type = enum_type_of(field, tables)?;
            let is_array = enum_type.dimensions > 0;
            Some(Chunk::Text(if is_array { "::text[]" } else { "::text" }))
        });
    }

    /// The chunks of each field, without the separators.
    pub(super) fn fields(&self) -> impl Iterator<Item = &[Chunk]> {
        self.chunks
            .split(|chunk| matches!(chunk, Chunk::FieldSeparator))
    }

    /// Appends to each field what `suffix` gives for it.
    fn extend_fields(&mut self, mut suffix: impl FnMut(&[Chunk]) -> Option<Chunk>) {
        let mut extended = Self::default();
        for (index, field) in self.fields().enumerate() {
            if index > 0 {
                extended.push_field_separator();
            }
            extended.chunks.extend_from_slice(field);
            extended.chunks.extend(suffix(field));
        }
        *self = extended;
    }
}

/// The name from `as_`, or that of the column that the field is.
fn field_name(field: &[Chunk]) -> Option<&'static str> {
    match field {
        [Chunk::Column { name, .. }] | [.., Chunk::FieldName(name)] => Some(name),
        _ => None,
    }
}

/// The type of the field when it is a column of `tables` whose type is an enum or an
/// array of one.
fn enum_type_of(field: &[Chunk], tables: &[TableInfo]) -> Option<SqlType> {
    let [
        Chunk::Column {
            schema,
            table,
            name,
        },
    ] = field
    else {
        return None;
    };
    let table = tables
        .iter()
        .find(|info| info.qualifier() == (*schema, *table))?;
    let column = table.columns.iter().find(|info| info.name == *name)?;
    column
        .sql_type
        .filter(|sql_type| sql_type.pg_enum.is_some())
}
