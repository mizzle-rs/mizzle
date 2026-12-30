//! Inserts, updates and deletes as CTEs, run on Postgres. Setup and isolation
//! are described in `common/mod.rs`. The cases ported from Drizzle are in
//! `common_pt2.rs`.

mod common;

use common::{connect, postgres_error};
use mizzle::prelude::*;
use mizzle_postgres::tokio_postgres::error::SqlState;

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "carts")]
struct Cart {
    id: i32,
    customer: String,
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "archived_carts")]
struct ArchivedCart {
    id: i32,
    customer: String,
}

struct Deleted;

impl Alias for Deleted {
    const NAME: &'static str = "deleted";
}

struct Archived;

impl Alias for Archived {
    const NAME: &'static str = "archived";
}

const CARTS: &str = "
    create temporary table carts (id integer not null, customer text not null);
    create temporary table archived_carts (id integer not null, customer text not null);
    insert into carts values (1, 'John'), (2, 'Jane');
";

fn cart(id: i32, customer: &str) -> Cart {
    Cart {
        id,
        customer: customer.to_owned(),
    }
}

// The select after the CTE sees the tables as they were before the write.
#[tokio::test]
async fn a_query_reads_the_written_rows_only_through_the_cte() {
    let db = connect(CARTS).await;
    let deleted = carts.cte_alias::<Deleted>();

    let rows = db
        .with([delete(carts)
            .where_(eq(carts.id, 1))
            .returning()
            .as_cte(deleted)])
        .select(())
        .from(carts)
        .left_join(cte(deleted), eq(deleted.id, carts.id))
        .order_by(carts.id)
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [
            (cart(1, "John"), Some(cart(1, "John"))),
            (cart(2, "Jane"), None),
        ]
    );
    let left = db.select(()).from(carts).all().await.unwrap();
    assert_eq!(left, [cart(2, "Jane")]);
}

#[tokio::test]
async fn a_write_without_returning_runs_beside_the_query() {
    let db = connect(CARTS).await;

    let archived = db
        .with([delete(carts).where_(eq(carts.id, 1)).as_cte(Deleted)])
        .insert(archived_carts)
        .values(&ArchivedCart {
            id: 1,
            customer: "John".to_owned(),
        })
        .await
        .unwrap();

    assert_eq!(archived, 1);
    let left = db.select(()).from(carts).all().await.unwrap();
    assert_eq!(left, [cart(2, "Jane")]);
}

#[tokio::test]
async fn an_insert_cte_of_no_rows_has_no_rows() {
    let db = connect(CARTS).await;
    let archived = archived_carts.cte_alias::<Archived>();
    let no_carts: &[ArchivedCart] = &[];

    let rows = db
        .with([insert(archived_carts)
            .values(no_carts)
            .returning()
            .as_cte(archived)])
        .select((carts.id, archived.id))
        .from(carts)
        .left_join(cte(archived), eq(archived.id, carts.id))
        .order_by(carts.id)
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [(1, None), (2, None)]);
}

// An insert of no rows alone skips the database. With a write in front of it,
// it must not.
#[tokio::test]
async fn an_insert_of_no_rows_still_runs_the_writes_before_it() {
    let db = connect(CARTS).await;
    let no_carts: &[ArchivedCart] = &[];
    let delete_cart = |id: i32| delete(carts).where_(eq(carts.id, id)).as_cte(Deleted);

    let inserted = db
        .with([delete_cart(1)])
        .insert(archived_carts)
        .values(no_carts)
        .await
        .unwrap();
    assert_eq!(inserted, 0);
    assert_eq!(
        db.select(()).from(carts).all().await.unwrap(),
        [cart(2, "Jane")]
    );

    let returned = db
        .with([delete_cart(2)])
        .insert(archived_carts)
        .values(no_carts)
        .returning()
        .await
        .unwrap();
    assert_eq!(returned, []);
    assert_eq!(db.select(()).from(carts).all().await.unwrap(), []);
}

// Postgres runs a write only in a CTE of the outermost query.
#[tokio::test]
async fn a_write_in_a_cte_of_a_subquery_is_an_error() {
    let db = connect(CARTS).await;
    let deleted = carts.cte_alias::<Deleted>();
    let deleted_ids = with([delete(carts).returning().as_cte(deleted)])
        .select((deleted.id,))
        .from(cte(deleted));

    let query = db
        .select(())
        .from(archived_carts)
        .where_(in_array(archived_carts.id, deleted_ids));
    let error = query.all().await.unwrap_err();

    let error = postgres_error(error);
    assert_eq!(error.code(), Some(&SqlState::FEATURE_NOT_SUPPORTED));
}
