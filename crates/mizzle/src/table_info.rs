//! [`TableInfo`]: the constants of a [`Table`] as a value, for the SQL renderer.
//!
//! The functions below it fail the build when two tables of one query have the
//! same name. Postgres would then reject the query or, worse, read the wrong
//! table. They run in `const` blocks, so `cargo build` reports them and
//! `cargo check` does not (decision #78).

use crate::{ColumnInfo, FromSet, Table};

/// What a [`FromSet`] knows about one of its tables: the [`Table`]
/// constants, as a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct TableInfo {
    /// The Postgres schema, [`Table::SCHEMA`].
    pub schema: Option<&'static str>,
    /// The SQL table name, [`Table::NAME`].
    pub name: &'static str,
    /// The columns, [`Table::COLUMNS`].
    pub columns: &'static [ColumnInfo],
    /// The alias, [`Table::ALIAS`].
    pub alias: Option<&'static str>,
}

impl TableInfo {
    pub(crate) const fn of<T: Table>() -> Self {
        Self {
            schema: T::SCHEMA,
            name: T::NAME,
            columns: T::COLUMNS,
            alias: T::ALIAS,
        }
    }

    /// What qualifies the table's columns, as schema and name: the alias
    /// alone when there is one (`"customer"."id"`), else the schema and the
    /// table name (`"shop"."orders"."id"`).
    pub(crate) const fn qualifier(&self) -> (Option<&'static str>, &'static str) {
        match self.alias {
            Some(alias) => (None, alias),
            None => (self.schema, self.name),
        }
    }

    /// Whether Postgres can tell the columns of `self` and `other` apart in
    /// one query. Two tables of the same name need different schemas, both
    /// written out: `"id"` of `"users"` is ambiguous beside `"shop"."users"`.
    const fn is_distinct_from(&self, other: &TableInfo) -> bool {
        let (schema, name) = self.qualifier();
        let (other_schema, other_name) = other.qualifier();
        if !is_same_text(name, other_name) {
            return true;
        }
        match (schema, other_schema) {
            (Some(schema), Some(other_schema)) => !is_same_text(schema, other_schema),
            _ => false,
        }
    }
}

/// `a == b`, which a `const fn` cannot write yet.
const fn is_same_text(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut index = 0;
    while index < a.len() {
        if a[index] != b[index] {
            return false;
        }
        index += 1;
    }
    true
}

/// Fails the build when `B` cannot be added to the tables of `S` because one
/// of them has the same name. Call it in a `const` block of the public
/// method that adds the table, so the error points at the caller's code.
pub(crate) const fn check_name_is_free<S: FromSet, B: Table>() {
    assert!(
        is_name_free(&TableInfo::of::<B>(), S::TABLES),
        "this adds a table whose name is already used in the query: give one of the two an alias (see `mizzle::Alias`)"
    );
}

/// Fails the build when the subquery over `S` cannot name the outer tables `O`,
/// because one of its own tables has the same name: Postgres would read the
/// columns of the outer one from that table, without an error. Call it in a
/// `const` block, as [`check_name_is_free`].
pub(crate) const fn check_outer_names_are_free<S: FromSet, O: FromSet>() {
    let mut index = 0;
    while index < O::TABLES.len() {
        assert!(
            is_name_free(&O::TABLES[index], S::TABLES),
            "a table of this subquery has the same name as a table of the outer query: give one of the two an alias (see `mizzle::Alias`)"
        );
        index += 1;
    }
}

/// Whether Postgres can tell `table` apart from every one of `tables`.
const fn is_name_free(table: &TableInfo, tables: &[TableInfo]) -> bool {
    let mut index = 0;
    while index < tables.len() {
        if !table.is_distinct_from(&tables[index]) {
            return false;
        }
        index += 1;
    }
    true
}

/// How many columns the tables have together.
pub(crate) const fn column_count(tables: &[TableInfo]) -> usize {
    let mut count = 0;
    let mut index = 0;
    while index < tables.len() {
        count += tables[index].columns.len();
        index += 1;
    }
    count
}

/// Fails the build when another table of `S` has the same name as `T`, whatever
/// their schemas. A lock names its table without the schema, and Postgres locks
/// the first table of that name without an error. Call it in a `const` block,
/// as [`check_name_is_free`].
pub(crate) const fn check_name_is_unique<S: FromSet, T: Table>() {
    let (_, name) = TableInfo::of::<T>().qualifier();
    let mut uses = 0;
    let mut index = 0;
    while index < S::TABLES.len() {
        let (_, other_name) = S::TABLES[index].qualifier();
        if is_same_text(name, other_name) {
            uses += 1;
        }
        index += 1;
    }
    assert!(
        uses <= 1,
        "this locks a table whose name another table in the query also has: give one of the two an alias (see `mizzle::Alias`)"
    );
}
