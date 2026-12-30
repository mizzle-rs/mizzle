//! A view is created after the views that it reads, ported from Drizzle's
//! `drizzle-kit/tests/postgres/pg-view-dependencies.test.ts`. Drizzle's tests look at the
//! list of what a view reads, and these at the order of the statements.

#![expect(
    dead_code,
    reason = "nothing reads the rows of a view here, only its columns are used"
)]

mod migration;

use migration::{create, statements};
use mizzle::prelude::*;
use mizzle::{MaterializedView, Schema, View, ViewQuery};

/// The table and the views of Drizzle's tests, which have the same column.
macro_rules! rows_with_an_id {
    ($(#[table($($argument:tt)+)] $row:ident),+ $(,)?) => {
        $(
            #[derive(Table)]
            #[table($($argument)+)]
            struct $row {
                id: Option<i32>,
            }
        )+
    };
}

rows_with_an_id!(
    #[table(name = "t")]
    T,
    #[table(view, name = "v1")]
    V1,
    #[table(view, name = "v2")]
    V2,
    #[table(view, name = "mv")]
    Mv,
    #[table(view, schema = "s", name = "sv")]
    Sv,
    #[table(view, name = "ex")]
    Ex,
    #[table(view, name = "target")]
    Target,
    #[table(subquery, name = "sq")]
    Sq,
    #[table(subquery, name = "w")]
    W,
);

struct X;

impl Alias for X {
    const NAME: &'static str = "x";
}

/// `target` is the first view of the schema, so only what it reads can come before it.
fn schema_with<I>(target_query: impl ViewQuery<(Option<i32>,), I>) -> Schema {
    Schema::new()
        .table(t)
        .view(View::new(target, target_query))
        .view(View::new(v1, select(()).from(t)))
        .view(View::new(v2, select(()).from(t)))
        .view(View::new(sv, select(()).from(t)))
        .view(MaterializedView::new(mv, select(()).from(t)))
}

/// The views that are created before `target`, after Postgres created all of them.
async fn created_before_target<I>(query: impl ViewQuery<(Option<i32>,), I>) -> Vec<String> {
    let statements = create(&schema_with(query)).await;
    let views = statements.iter().filter(|sql| sql.contains(" VIEW "));
    let names = views.map(|sql| sql.split(" AS (").next().unwrap_or_default());
    names
        .take_while(|name| !name.contains("\"target\""))
        .map(str::to_owned)
        .collect()
}

const V1_FIRST: [&str; 1] = ["CREATE VIEW \"v1\""];

// drizzle-kit/tests/postgres/pg-view-dependencies.test.ts:43
#[tokio::test]
async fn from_view() {
    let query = select(()).from(v1);
    assert_eq!(created_before_target(query).await, V1_FIRST);
}

// drizzle-kit/tests/postgres/pg-view-dependencies.test.ts:49
#[tokio::test]
async fn subquery_in_where() {
    let query = select(())
        .from(t)
        .where_(in_array(t.id, select((v2.id,)).from(v2)));
    assert_eq!(
        created_before_target(query).await,
        ["CREATE VIEW \"v1\"", "CREATE VIEW \"v2\""]
    );
}

// drizzle-kit/tests/postgres/pg-view-dependencies.test.ts:57
#[tokio::test]
async fn subquery_in_from() {
    let query = select(()).from(select((v1.id,)).from(v1).as_(sq));
    assert_eq!(created_before_target(query).await, V1_FIRST);
}

// drizzle-kit/tests/postgres/pg-view-dependencies.test.ts:63
#[tokio::test]
async fn cte_of_a_view() {
    let query = with([select((v1.id,)).from(v1).as_cte(w)])
        .select(())
        .from(cte(w));
    assert_eq!(created_before_target(query).await, V1_FIRST);
}

// drizzle-kit/tests/postgres/pg-view-dependencies.test.ts:72
#[tokio::test]
async fn views_interpolated_into_raw_sql() {
    let query = sql!("select {} from {} join {} on true", v1.id, v1, mv);
    assert_eq!(
        created_before_target(query).await,
        [
            "CREATE VIEW \"v1\"",
            "CREATE VIEW \"v2\"",
            "CREATE VIEW \"s\".\"sv\"",
            "CREATE MATERIALIZED VIEW \"mv\"",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-view-dependencies.test.ts:81
#[tokio::test]
async fn materialized_view() {
    let query = select(()).from(mv);
    let before = created_before_target(query).await;
    assert!(before.contains(&"CREATE MATERIALIZED VIEW \"mv\"".to_owned()));
}

// drizzle-kit/tests/postgres/pg-view-dependencies.test.ts:87
#[tokio::test]
async fn view_in_another_schema() {
    let query = select(()).from(sv);
    let before = created_before_target(query).await;
    assert!(before.contains(&"CREATE VIEW \"s\".\"sv\"".to_owned()));
}

// drizzle-kit/tests/postgres/pg-view-dependencies.test.ts:93
#[tokio::test]
async fn set_operator() {
    let query = select((v1.id,)).from(v1).union(select((v2.id,)).from(v2));
    assert_eq!(
        created_before_target(query).await,
        ["CREATE VIEW \"v1\"", "CREATE VIEW \"v2\""]
    );
}

// drizzle-kit/tests/postgres/pg-view-dependencies.test.ts:102
#[tokio::test]
async fn exists_subquery() {
    let query = select(()).from(t).where_(exists(select(()).from(v1)));
    assert_eq!(created_before_target(query).await, V1_FIRST);
}

// drizzle-kit/tests/postgres/pg-view-dependencies.test.ts:108
#[tokio::test]
async fn subquery_in_select_fields() {
    let first = select((v1.id,)).from(v1).limit(1);
    let query = select((sql!(Option<i32>, "{}", first.as_value()),)).from(t);
    assert_eq!(created_before_target(query).await, V1_FIRST);
}

// drizzle-kit/tests/postgres/pg-view-dependencies.test.ts:116
#[tokio::test]
async fn joined_subquery() {
    let query = select((t.id,))
        .from(t)
        .left_join(select((v1.id,)).from(v1).as_(sq), sql!("true"));
    assert_eq!(created_before_target(query).await, V1_FIRST);
}

// drizzle-kit/tests/postgres/pg-view-dependencies.test.ts:124
#[tokio::test]
async fn lateral_join() {
    let query = select((t.id,))
        .from(t)
        .left_join_lateral(select((v1.id,)).from(v1).as_(sq), sql!("true"));
    assert_eq!(created_before_target(query).await, V1_FIRST);
}

// drizzle-kit/tests/postgres/pg-view-dependencies.test.ts:132. Every query here is made
// without a callback.
#[tokio::test]
async fn query_builder_instead_of_callback() {
    let query = select((v1.id,)).from(v1);
    assert_eq!(created_before_target(query).await, V1_FIRST);
}

/// The statements that create the views of `schema`, for a schema that needs a view which
/// no migration creates.
fn first_view(schema: &Schema) -> String {
    let statements = statements(&Schema::new(), schema);
    let mut views = statements.into_iter().filter(|sql| sql.contains(" VIEW "));
    views.next().unwrap_or_default()
}

// drizzle-kit/tests/postgres/pg-view-dependencies.test.ts:139
#[test]
fn existing_view_in_deps() {
    let query = select(()).from(ex);
    assert_eq!(
        first_view(&schema_with(query)),
        "CREATE VIEW \"target\" AS (select \"id\" from \"ex\");"
    );
}

// drizzle-kit/tests/postgres/pg-view-dependencies.test.ts:146
#[test]
fn existing_parent_view() {
    let without_target = Schema::new()
        .table(t)
        .view(View::new(v1, select(()).from(t)));
    assert_eq!(
        first_view(&without_target),
        "CREATE VIEW \"v1\" AS (select \"id\" from \"t\");"
    );
    assert_eq!(statements(&Schema::new(), &without_target).len(), 2);
}

// drizzle-kit/tests/postgres/pg-view-dependencies.test.ts:154. Drizzle does not detect the
// three below.
#[tokio::test]
async fn joined_view() {
    let query = select((t.id,)).from(t).left_join(v1, eq(v1.id, t.id));
    assert_eq!(created_before_target(query).await, V1_FIRST);
}

// drizzle-kit/tests/postgres/pg-view-dependencies.test.ts:162
#[tokio::test]
async fn aliased_view() {
    let query = select(()).from(v1.alias::<X>());
    assert_eq!(created_before_target(query).await, V1_FIRST);
}

// drizzle-kit/tests/postgres/pg-view-dependencies.test.ts:167
#[tokio::test]
async fn plain_text_name_in_raw_sql() {
    let query = sql!("select * from v1");
    assert_eq!(created_before_target(query).await, V1_FIRST);
}
