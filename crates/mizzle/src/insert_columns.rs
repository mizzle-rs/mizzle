//! [`InsertBuilder::columns`]: an insert that lists its columns, Drizzle's
//! `insert(table, 'name', 'note')`
//! (`drizzle-orm/src/pg-core/query-builders/insert.ts`).
//!
//! Drizzle finds a value by the name of its column. A row of values has no
//! names here, so it is a tuple in the order of the list, as in SQL. The rows
//! can also come from a query, see `insert_select.rs`.

use crate::type_rules::{ColumnValue, Insertable, ListedTypes};
use crate::write_clauses::InsertSource;
use crate::{Column, Insert, InsertBuilder, InsertCells, IntoValue, Table, WholeRows};

impl<T: Table, D, O> InsertBuilder<T, D, WholeRows, O> {
    /// Lists the columns to write, a tuple of 1 to 12 columns of the table. The
    /// other columns get their default. Their values follow in
    /// [`values`](InsertBuilder::values), or come from a [query](Self::select).
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     #[column(generated_always_as_identity)]
    ///     id: i32,
    ///     name: String,
    ///     note: Option<String>,
    /// }
    ///
    /// let (sql, _) = insert(users)
    ///     .columns((users.name, users.note))
    ///     .values([("John", None), ("Jane", Some("new".to_owned()))])
    ///     .to_sql();
    /// assert_eq!(sql, r#"insert into "users" ("name", "note") values ($1, $2), ($3, $4)"#);
    /// ```
    ///
    /// A generated column cannot be listed, except an identity column after
    /// [`overriding_system_value`](Self::overriding_system_value).
    ///
    /// The list must have every column that needs a value: one that is not an
    /// `Option` and that Postgres does not fill. It fills a column with
    /// `#[column(default = ..)]`, an identity column, a generated column and a
    /// serial (`#[column(sql_type = "serial")]`). `cargo build` reports a missing
    /// one, `cargo check` does not. A `default_fn` or `on_update_fn` does not
    /// help, because an insert with a list does not call it.
    ///
    /// ```compile_fail,E0080
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     name: String,
    ///     role: String,
    /// }
    ///
    /// insert(users).columns((users.name,)).values(("John",)); // `role` is missing
    /// ```
    ///
    /// A column listed twice is left to Postgres, which reports it when the query
    /// runs.
    pub fn columns<C: InsertColumns<T, O>>(self, columns: C) -> InsertBuilder<T, D, C::Values, O> {
        const { check_no_column_is_missing::<T, O, C>() };
        self.with_columns(columns.column_names())
    }
}

/// Fails the build when the list `C` lacks a column of `T` that needs a value.
///
/// It compares numbers, because a column's type does not say which column it is.
/// A column listed twice can therefore hide a missing one. Postgres refuses that
/// insert too.
const fn check_no_column_is_missing<T: Table, O, C: InsertColumns<T, O>>() {
    let mut needed = 0;
    let mut index = 0;
    while index < T::COLUMNS.len() {
        if T::COLUMNS[index].needs_value {
            needed += 1;
        }
        index += 1;
    }
    assert!(
        C::NEEDED_COLUMNS >= needed,
        "this insert does not list every column that needs a value: add each column that is not an `Option` and has no default in the database, or give it one with `#[column(default = ..)]`"
    );
}

impl<T: Table, D, C: ListedTypes, O> InsertBuilder<T, D, C, O> {
    /// Sets the values of the listed columns: one row, which is a tuple in the
    /// order of the list, or an array or a `Vec` of them. A value is what
    /// [`PartialRow::set`](crate::PartialRow::set) takes. Write
    /// `sql!("default")` where a row wants the column's default.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     #[column(generated_always_as_identity)]
    ///     id: i32,
    ///     name: String,
    ///     #[column(default = "customer")]
    ///     role: String,
    /// }
    ///
    /// let (sql, params) = insert(users)
    ///     .columns((users.name, users.role))
    ///     .values(("John", sql!("default")))
    ///     .to_sql();
    /// assert_eq!(sql, r#"insert into "users" ("name", "role") values ($1, default)"#);
    /// assert_eq!(params, [Value::Text("John".to_owned())]);
    /// ```
    ///
    /// Postgres takes at most 65535 parameters in one query, one for each value.
    /// The docs of `values` without a column list show how to split a long list.
    pub fn values<R: ListedRows<T, C>>(self, rows: R) -> Insert<T, D> {
        let mut cells = InsertCells::default();
        rows.push_cells(&mut cells);
        self.with_source(InsertSource::Values(cells))
    }
}

/// The column list of an insert into table `T`, as [`InsertBuilder::columns`]
/// takes it: a tuple of 1 to 12 columns. `O` is the state of the builder, which
/// decides whether an identity column can be listed ([`Insertable`]).
///
/// ```
/// use mizzle::type_rules::SystemValue;
/// use mizzle::{InsertColumns, Table};
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
/// }
///
/// fn names<C>(columns: C) -> Vec<&'static str>
/// where
///     C: InsertColumns<UserTable, SystemValue, Values = (i32, String)>,
/// {
///     columns.column_names()
/// }
///
/// assert_eq!(names((users.id, users.name)), ["id", "name"]);
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a tuple of columns of `{T}`",
    label = "expected a tuple of 1 to 12 columns of the inserted table"
)]
pub trait InsertColumns<T, O> {
    /// The tuple of the columns' types.
    type Values;

    /// How many of the columns need a value: they are not an `Option`, and
    /// Postgres has no default for them.
    const NEEDED_COLUMNS: usize;

    /// The SQL names of the columns, in list order.
    fn column_names(&self) -> Vec<&'static str>;
}

/// The values of the listed columns `C` of an insert into table `T`: one row, a
/// tuple with one value for each column, or an array or a `Vec` of rows.
///
/// ```
/// use mizzle::{InsertCells, ListedRows, Table};
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
/// }
///
/// fn cell_count(rows: impl ListedRows<UserTable, (i32, String)>) -> usize {
///     let mut cells = InsertCells::default();
///     rows.push_cells(&mut cells);
///     cells.len()
/// }
///
/// assert_eq!(cell_count((1, "John")), 2);
/// assert_eq!(cell_count([(1, "John"), (2, "Jane")]), 4);
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a row of the listed columns `{C}`, or a list of them",
    label = "expected a tuple with one value for each listed column, or an array or `Vec` of them"
)]
pub trait ListedRows<T, C> {
    /// Appends one cell per listed column, row after row.
    fn push_cells(self, cells: &mut InsertCells);
}

impl<T, C, R: ListedRows<T, C>, const N: usize> ListedRows<T, C> for [R; N] {
    fn push_cells(self, cells: &mut InsertCells) {
        for row in self {
            row.push_cells(cells);
        }
    }
}

impl<T, C, R: ListedRows<T, C>> ListedRows<T, C> for Vec<R> {
    fn push_cells(self, cells: &mut InsertCells) {
        for row in self {
            row.push_cells(cells);
        }
    }
}

// `InsertColumns`, `ListedTypes` and `ListedRows` for tuples of 1 to 12 columns
// of one table. Each element is `index ColumnType Kind Value`.
macro_rules! tuple_insert_columns {
    ($($index:tt $column:ident $kind:ident $value:ident),+) => {
        impl<T, O, $($column: IntoValue, $kind: Insertable<O>),+> InsertColumns<T, O>
            for ($(Column<T, $column, $kind>,)+)
        {
            type Values = ($($column,)+);

            const NEEDED_COLUMNS: usize =
                0 $(+ (!$column::NULLABLE && !$kind::HAS_DEFAULT) as usize)+;

            fn column_names(&self) -> Vec<&'static str> {
                vec![$(self.$index.name()),+]
            }
        }

        impl<$($column),+> ListedTypes for ($($column,)+) {}

        impl<T, $($column, $value: ColumnValue<$column, T>),+> ListedRows<T, ($($column,)+)>
            for ($($value,)+)
        {
            fn push_cells(self, cells: &mut InsertCells) {
                $(cells.push(self.$index.into_cell());)+
            }
        }
    };
}

tuple_insert_columns!(0 C0 K0 V0);
tuple_insert_columns!(0 C0 K0 V0, 1 C1 K1 V1);
tuple_insert_columns!(0 C0 K0 V0, 1 C1 K1 V1, 2 C2 K2 V2);
tuple_insert_columns!(0 C0 K0 V0, 1 C1 K1 V1, 2 C2 K2 V2, 3 C3 K3 V3);
tuple_insert_columns!(0 C0 K0 V0, 1 C1 K1 V1, 2 C2 K2 V2, 3 C3 K3 V3, 4 C4 K4 V4);
tuple_insert_columns!(0 C0 K0 V0, 1 C1 K1 V1, 2 C2 K2 V2, 3 C3 K3 V3, 4 C4 K4 V4, 5 C5 K5 V5);
tuple_insert_columns!(
    0 C0 K0 V0, 1 C1 K1 V1, 2 C2 K2 V2, 3 C3 K3 V3, 4 C4 K4 V4, 5 C5 K5 V5, 6 C6 K6 V6
);
tuple_insert_columns!(
    0 C0 K0 V0, 1 C1 K1 V1, 2 C2 K2 V2, 3 C3 K3 V3, 4 C4 K4 V4, 5 C5 K5 V5, 6 C6 K6 V6, 7 C7 K7 V7
);
tuple_insert_columns!(
    0 C0 K0 V0, 1 C1 K1 V1, 2 C2 K2 V2, 3 C3 K3 V3, 4 C4 K4 V4, 5 C5 K5 V5, 6 C6 K6 V6,
    7 C7 K7 V7, 8 C8 K8 V8
);
tuple_insert_columns!(
    0 C0 K0 V0, 1 C1 K1 V1, 2 C2 K2 V2, 3 C3 K3 V3, 4 C4 K4 V4, 5 C5 K5 V5, 6 C6 K6 V6,
    7 C7 K7 V7, 8 C8 K8 V8, 9 C9 K9 V9
);
tuple_insert_columns!(
    0 C0 K0 V0, 1 C1 K1 V1, 2 C2 K2 V2, 3 C3 K3 V3, 4 C4 K4 V4, 5 C5 K5 V5, 6 C6 K6 V6,
    7 C7 K7 V7, 8 C8 K8 V8, 9 C9 K9 V9, 10 C10 K10 V10
);
tuple_insert_columns!(
    0 C0 K0 V0, 1 C1 K1 V1, 2 C2 K2 V2, 3 C3 K3 V3, 4 C4 K4 V4, 5 C5 K5 V5, 6 C6 K6 V6,
    7 C7 K7 V7, 8 C8 K8 V8, 9 C9 K9 V9, 10 C10 K10 V10, 11 C11 K11 V11
);
