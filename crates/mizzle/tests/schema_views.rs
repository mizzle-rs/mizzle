//! The views of a schema, as `mizzle-kit` reads them: the text of the query and the names
//! of its columns.

use mizzle::prelude::*;
use mizzle::{MaterializedView, Schema, SchemaView, View};

#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod tables {
    use mizzle::Table;

    #[derive(Table)]
    #[table(schema = "my_schema", name = "users")]
    pub struct User {
        id: i32,
        name: Option<String>,
        city: String,
    }

    #[derive(Table)]
    #[table(view, name = "view")]
    pub struct ViewRow {
        id: i32,
        name: Option<String>,
    }

    #[derive(Table)]
    #[table(view, name = "existing_view")]
    pub struct ExistingViewRow {
        id: i32,
        name: Option<String>,
    }

    #[derive(Table)]
    #[table(view, name = "materialized_view")]
    pub struct MaterializedViewRow {
        id: i32,
        name: Option<String>,
    }

    #[derive(Table)]
    #[table(view, schema = "my_schema", name = "schema_view")]
    pub struct SchemaViewRow {
        id: i32,
        name: Option<String>,
    }

    #[derive(Table)]
    #[table(view, name = "city_counts")]
    pub struct CityCount {
        city: String,
        users: i64,
    }

    #[derive(Table)]
    #[table(view, name = "same_users")]
    pub struct SameUser {
        id: i32,
        name: Option<String>,
        city: String,
    }
}

use tables::{city_counts, existing_view, materialized_view, same_users, schema_view, users, view};

fn listed(new: impl Into<SchemaView>) -> SchemaView {
    let schema = Schema::new().view(new);
    assert_eq!(schema.views().len(), 1);
    schema.views()[0].clone()
}

// drizzle-orm/type-tests/pg/alias.ts:86, :99, :112, :124, :137, :149 and :161: whether a
// view is `existing`. Here it is when no schema lists it.
#[test]
fn a_view_exists_already_when_the_schema_does_not_list_it() {
    let query = select((users.id, users.name)).from(users);
    let schema = Schema::new()
        .view(View::new(view, query.clone()))
        .view(MaterializedView::new(materialized_view, query.clone()))
        .view(View::new(schema_view, query));
    let views: Vec<_> = (schema.views().iter())
        .map(|it| (it.schema, it.name, it.materialized))
        .collect();
    assert_eq!(
        views,
        [
            (None, "view", false),
            (None, "materialized_view", true),
            (Some("my_schema"), "schema_view", false),
        ]
    );
    assert_eq!(
        select(()).from(existing_view).to_sql().0,
        r#"select "id", "name" from "existing_view""#
    );
}

// `create view` takes no parameters.
#[test]
fn values_are_written_into_the_query() {
    let query = select((users.id, users.name))
        .from(users)
        .where_(and([
            eq(users.city, "O'Fallon"),
            in_array(users.id, [1, 2]),
            sql!("{} <> {}", users.name, "?"),
        ]))
        .limit(10);
    assert_eq!(
        listed(View::new(view, query)).definition,
        r#"select "id", "name" from "my_schema"."users" where (("my_schema"."users"."city" = 'O''Fallon') and ("my_schema"."users"."id" in (1, 2)) and ("my_schema"."users"."name" <> '?')) limit 10"#
    );
    let query = sql!("select * from {} where {} = {}", users, users.id, 7);
    assert_eq!(
        listed(View::new(view, query)).definition,
        r#"select * from "my_schema"."users" where "my_schema"."users"."id" = 7"#
    );
}

#[test]
fn an_expression_gets_the_name_of_its_field() {
    let query = select((users.city, count()))
        .from(users)
        .group_by(users.city);
    let counts = listed(View::new(city_counts, query));
    assert_eq!(
        counts.definition,
        r#"select "city", count(*) as "users" from "my_schema"."users" group by "my_schema"."users"."city""#
    );
    assert_eq!(counts.columns, ["city", "users"]);
    assert_eq!(counts.query_columns, Some(vec!["city", "users"]));
}

#[test]
fn a_column_keeps_its_name() {
    let query = select((users.id.as_("user_id"), users.name)).from(users);
    let named = listed(View::new(view, query));
    assert_eq!(named.columns, ["id", "name"]);
    assert_eq!(named.query_columns, Some(vec!["user_id", "name"]));
}

#[test]
fn a_view_can_have_whole_rows_of_a_table() {
    let everyone = listed(View::new(same_users, select(()).from(users)));
    assert_eq!(
        everyone.definition,
        r#"select "id", "name", "city" from "my_schema"."users""#
    );
    assert_eq!(everyone.query_columns, Some(vec!["id", "name", "city"]));
}

#[test]
fn nothing_knows_the_columns_of_a_query_in_sql() {
    let written = listed(View::new(view, sql!("select 1 as id, null as name")));
    assert_eq!(written.query_columns, None);
}
