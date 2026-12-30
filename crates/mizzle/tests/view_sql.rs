//! Views (`#[table(view)]`), rendered with `to_sql()` and no database. A view
//! reads like a table: Drizzle renders its name, schema and alias the same way
//! (`drizzle-orm/src/pg-core/dialect.ts:412`, `:440`).
//!
//! A struct says nothing about the query behind its view, or whether the view
//! is materialized. So one struct stands for several of Drizzle's views here.

mod row_type;

use mizzle::prelude::*;
use row_type::assert_row;

#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod tables {
    use mizzle::Table;

    // The tables and views of `type-tests/pg/alias.ts:11` to `:39`.
    #[derive(Table)]
    #[table(schema = "my_schema", name = "table", ident = schema_table)]
    pub struct SchemaRow {
        pub id: i32,
        pub name: Option<String>,
    }

    #[derive(Table)]
    #[table(view, name = "view")]
    pub struct ViewRow {
        pub id: i32,
        pub name: Option<String>,
    }

    #[derive(Table)]
    #[table(view, name = "existing_view")]
    pub struct ExistingViewRow {
        pub id: i32,
        pub name: Option<String>,
    }

    #[derive(Table)]
    #[table(view, name = "materialized_view")]
    pub struct MaterializedViewRow {
        pub id: i32,
        pub name: Option<String>,
    }

    #[derive(Table)]
    #[table(view, schema = "my_schema", name = "schema_view")]
    pub struct SchemaViewRow {
        pub id: i32,
        pub name: Option<String>,
    }

    #[derive(Table)]
    #[table(name = "users")]
    pub struct User {
        pub id: i32,
        pub name: Option<String>,
    }

    /// A row that nothing can insert: `Label` has no `IntoValue`.
    #[derive(Table)]
    #[table(view, name = "labels")]
    pub struct LabelRow {
        pub label: Label,
    }

    #[derive(mizzle::FromValue)]
    pub struct Label(String);
}

use tables::{
    ExistingViewRow, ExistingViewRowTable, LabelRow, MaterializedViewRow, MaterializedViewRowTable,
    SchemaRow, SchemaViewRow, SchemaViewRowTable, ViewRow, ViewRowTable, existing_view, labels,
    materialized_view, schema_table, schema_view, users, view,
};

/// The aliases of `type-tests/pg/alias.ts`.
struct AliasedView;

impl Alias for AliasedView {
    const NAME: &'static str = "aliased_view";
}

struct AliasedExistingView;

impl Alias for AliasedExistingView {
    const NAME: &'static str = "aliased_existing_view";
}

struct AliasedMaterializedView;

impl Alias for AliasedMaterializedView {
    const NAME: &'static str = "aliased_materialized_view";
}

struct AliasedSchemaTable;

impl Alias for AliasedSchemaTable {
    const NAME: &'static str = "aliased_schema_table";
}

struct AliasedSchemaView;

impl Alias for AliasedSchemaView {
    const NAME: &'static str = "aliased_schema_view";
}

// drizzle-orm/type-tests/pg/alias.ts:46 to :52
#[test]
fn a_view_has_no_alias() {
    assert_eq!(<ViewRowTable as Table>::ALIAS, None);
    assert_eq!(<ExistingViewRowTable as Table>::ALIAS, None);
    assert_eq!(<MaterializedViewRowTable as Table>::ALIAS, None);
    assert_eq!(<SchemaViewRowTable as Table>::ALIAS, None);
}

// drizzle-orm/type-tests/pg/alias.ts:83 to :90, :96 to :103, :109 to :115 and
// :146 to :152, without the flag `existing`, which only migrations need.
#[test]
fn an_alias_of_a_view_keeps_the_view_and_renames_it() {
    assert_eq!(
        <ViewRowTable<AliasedView> as Table>::ALIAS,
        Some("aliased_view")
    );
    assert_eq!(<ViewRowTable<AliasedView> as Table>::SCHEMA, None);

    let aliased = view.alias::<AliasedView>();
    let query = select(()).from(aliased).where_(eq(aliased.id, 1));
    assert_row::<ViewRow, _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        r#"select "id", "name" from "view" "aliased_view" where "aliased_view"."id" = $1"#
    );
}

// drizzle-orm/type-tests/pg/alias.ts:121 to :128, :134 to :140 and :158 to
// :164, without the flag `existing`.
#[test]
fn an_alias_of_a_schema_view_keeps_the_schema_in_from() {
    assert_eq!(
        <SchemaViewRowTable<AliasedSchemaView> as Table>::ALIAS,
        Some("aliased_schema_view")
    );
    assert_eq!(
        <SchemaViewRowTable<AliasedSchemaView> as Table>::SCHEMA,
        Some("my_schema")
    );

    let aliased = schema_view.alias::<AliasedSchemaView>();
    let query = select(()).from(aliased).where_(eq(aliased.id, 1));
    assert_row::<SchemaViewRow, _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        r#"select "id", "name" from "my_schema"."schema_view" "aliased_schema_view" where "aliased_schema_view"."id" = $1"#
    );
}

// drizzle-orm/type-tests/pg/alias.ts:187 and :190
#[test]
fn a_table_joins_a_view() {
    let aliased_table = schema_table.alias::<AliasedSchemaTable>();
    let aliased_view = schema_view.alias::<AliasedSchemaView>();

    let inner = select(())
        .from(aliased_table)
        .inner_join(aliased_view, sql!("true"));
    assert_row::<(SchemaRow, SchemaViewRow), _, _, _>(&inner);

    let left = select(())
        .from(aliased_table)
        .left_join(aliased_view, sql!("true"));
    assert_row::<(SchemaRow, Option<SchemaViewRow>), _, _, _>(&left);
    assert_eq!(
        left.to_sql().0,
        r#"select "aliased_schema_table"."id", "aliased_schema_table"."name", "aliased_schema_view"."id", "aliased_schema_view"."name" from "my_schema"."table" "aliased_schema_table" left join "my_schema"."schema_view" "aliased_schema_view" on true"#
    );
}

// drizzle-orm/type-tests/pg/alias.ts:203
#[test]
fn three_views_join() {
    let query = select(())
        .from(view.alias::<AliasedView>())
        .inner_join(existing_view.alias::<AliasedExistingView>(), sql!("true"))
        .left_join(
            materialized_view.alias::<AliasedMaterializedView>(),
            sql!("true"),
        );
    assert_row::<(ViewRow, ExistingViewRow, Option<MaterializedViewRow>), _, _, _>(&query);
}

#[test]
fn a_view_needs_no_value_that_an_insert_could_write() {
    let query = select(()).from(labels);
    assert_row::<LabelRow, _, _, _>(&query);
    assert_eq!(query.to_sql().0, r#"select "label" from "labels""#);
}

// Drizzle's `update().from(..)` takes a view (`query-builders/update.ts:487`).
#[test]
fn an_update_reads_a_view() {
    let (sql, _) = update(users)
        .from(view)
        .set(users.name, view.name)
        .where_(eq(users.id, view.id))
        .to_sql();
    assert_eq!(
        sql,
        r#"update "users" set "name" = "view"."name" from "view" where "users"."id" = "view"."id""#
    );
}

#[test]
fn an_insert_reads_a_view() {
    let (sql, _) = insert(users)
        .columns((users.id, users.name))
        .select(select((view.id, view.name)).from(view))
        .to_sql();
    assert_eq!(
        sql,
        r#"insert into "users" ("id", "name") select "id", "name" from "view""#
    );
}

#[test]
fn sql_names_a_view_with_its_schema() {
    let has_rows: Condition<ViewRowTable> = sql!("exists (select from {})", schema_view);
    let (sql, _) = select(()).from(view).where_(has_rows).to_sql();
    assert_eq!(
        sql,
        r#"select "id", "name" from "view" where exists (select from "my_schema"."schema_view")"#
    );
}

#[test]
fn whole_rows_of_a_view_are_a_cte() {
    let newest = view.cte_alias::<AliasedView>();
    let (sql, _) = with([select(()).from(view).limit(10).as_cte(newest)])
        .select(())
        .from(cte(newest))
        .to_sql();
    assert_eq!(
        sql,
        r#"with "aliased_view" as (select "id", "name" from "view" limit $1) select "aliased_view"."id", "aliased_view"."name" from "aliased_view""#
    );
}
