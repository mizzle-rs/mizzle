//! A filter set early, such as a tenant's, still holds after a later
//! `where_` (decision #63) or `set_where` (decision #71). Drizzle has no test
//! for a second call, so these cases are our own. Setup and isolation are
//! described in `common/mod.rs`.

mod common;

use common::connect;
use mizzle::prelude::*;

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "documents")]
struct Document {
    #[column(primary_key)]
    id: i32,
    tenant_id: i32,
    title: String,
}

/// Both tenants have a document titled `Plan`.
const DOCUMENTS: &str =
    "create temporary table documents (id integer primary key, tenant_id integer not null, title text not null);
    insert into documents values (1, 1, 'Plan'), (2, 1, 'Notes'), (3, 2, 'Plan');";

fn document(id: i32, tenant_id: i32, title: &str) -> Document {
    Document {
        id,
        tenant_id,
        title: title.to_owned(),
    }
}

#[tokio::test]
async fn select_keeps_the_tenant_filter() {
    let db = connect(DOCUMENTS).await;

    let selected = db
        .select(())
        .from(documents)
        .where_(eq(documents.tenant_id, 1))
        .where_(eq(documents.title, "Plan"))
        .all()
        .await
        .unwrap();

    assert_eq!(selected, [document(1, 1, "Plan")]);
}

#[tokio::test]
async fn update_keeps_the_tenant_filter() {
    let db = connect(DOCUMENTS).await;

    let updated = db
        .update(documents)
        .set(documents.title, "Old plan")
        .where_(eq(documents.tenant_id, 1))
        .where_(eq(documents.title, "Plan"))
        .returning()
        .await
        .unwrap();

    assert_eq!(updated, [document(1, 1, "Old plan")]);
}

#[tokio::test]
async fn delete_keeps_the_tenant_filter() {
    let db = connect(DOCUMENTS).await;

    let deleted = db
        .delete(documents)
        .where_(eq(documents.tenant_id, 1))
        .where_(eq(documents.title, "Plan"))
        .returning()
        .await
        .unwrap();

    assert_eq!(deleted, [document(1, 1, "Plan")]);
}

#[tokio::test]
async fn upsert_keeps_the_tenant_filter() {
    let db = connect(DOCUMENTS).await;
    let new_plans = [document(1, 1, "New plan"), document(3, 1, "New plan")];

    let updated = db
        .insert(documents)
        .values(&new_plans)
        .on_conflict_do_update(
            DoUpdate::target(documents.id)
                .set(documents.title, excluded(documents.title))
                .set_where(eq(documents.tenant_id, 1))
                .set_where(eq(documents.title, "Plan")),
        )
        .returning()
        .await
        .unwrap();

    assert_eq!(updated, [document(1, 1, "New plan")]);
}
