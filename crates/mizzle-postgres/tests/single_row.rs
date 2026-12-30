//! `one` and `optional` on every query that returns rows. Drizzle has neither
//! (its users write `const [user] = await ..`), so these cases are our own.
//! Setup and isolation are described in `common/mod.rs`.

mod common;

use common::connect;
use mizzle::QueryError;
use mizzle::prelude::*;
use mizzle_postgres::{Database, Error};

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "users")]
struct User {
    #[column(primary_key)]
    id: i32,
    name: String,
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "pets")]
struct Pet {
    #[column(primary_key)]
    id: i32,
    owner_id: i32,
}

/// Two users are named John. Only Jane has a pet.
const USERS: &str = "create temporary table users (id integer primary key, name text not null);
    create temporary table pets (id integer primary key, owner_id integer not null);
    insert into users values (1, 'John'), (2, 'John'), (3, 'Jane');
    insert into pets values (10, 3);";

fn user(id: i32, name: &str) -> User {
    User {
        id,
        name: name.to_owned(),
    }
}

#[expect(clippy::unwrap_used, reason = "test helper fails the test loudly")]
async fn all_users(db: &Database) -> Vec<User> {
    db.select(())
        .from(users)
        .order_by(users.id)
        .all()
        .await
        .unwrap()
}

#[track_caller]
fn assert_no_row(error: &Error) {
    assert!(
        matches!(error, Error::Query(QueryError::NoRow)),
        "{error:?}"
    );
}

#[track_caller]
fn assert_two_rows(error: &Error) {
    assert!(
        matches!(error, Error::Query(QueryError::TooManyRows { count: 2 })),
        "{error:?}"
    );
}

#[tokio::test]
async fn select_one_needs_exactly_one_row() {
    let db = connect(USERS).await;
    let named = |name| db.select(()).from(users).where_(eq(users.name, name));

    assert_eq!(named("Jane").one().await.unwrap(), user(3, "Jane"));
    assert_no_row(&named("Joe").one().await.unwrap_err());
    assert_two_rows(&named("John").one().await.unwrap_err());
}

#[tokio::test]
async fn select_optional_allows_no_row_but_not_two() {
    let db = connect(USERS).await;
    let named = |name| db.select(()).from(users).where_(eq(users.name, name));

    assert_eq!(
        named("Jane").optional().await.unwrap(),
        Some(user(3, "Jane"))
    );
    assert_eq!(named("Joe").optional().await.unwrap(), None);
    assert_two_rows(&named("John").optional().await.unwrap_err());
}

#[tokio::test]
async fn limit_one_picks_the_first_of_several_rows() {
    let db = connect(USERS).await;

    let newest = db
        .select(())
        .from(users)
        .order_by(desc(users.id))
        .limit(1)
        .optional()
        .await
        .unwrap();

    assert_eq!(newest, Some(user(3, "Jane")));
}

#[tokio::test]
async fn a_joined_row_comes_back_as_one_tuple() {
    let db = connect(USERS).await;
    let with_pet = |id| {
        db.select(())
            .from(users)
            .left_join(pets, eq(pets.owner_id, users.id))
            .where_(eq(users.id, id))
    };

    let pet = Pet {
        id: 10,
        owner_id: 3,
    };
    assert_eq!(
        with_pet(3).one().await.unwrap(),
        (user(3, "Jane"), Some(pet))
    );
    assert_eq!(
        with_pet(1).optional().await.unwrap(),
        Some((user(1, "John"), None))
    );
}

#[tokio::test]
async fn insert_returns_the_one_inserted_row() {
    let db = connect(USERS).await;
    let no_rows: &[User] = &[];

    let inserted = db.insert(users).values(&user(4, "Joe")).returning();
    assert_eq!(inserted.one().await.unwrap(), user(4, "Joe"));

    let nothing = db.insert(users).values(no_rows).returning();
    assert_no_row(&nothing.clone().one().await.unwrap_err());
    assert_eq!(nothing.optional().await.unwrap(), None);
}

#[tokio::test]
async fn insert_that_skips_a_conflict_returns_no_row() {
    let db = connect(USERS).await;
    let add = |new: User| {
        db.insert(users)
            .values(&new)
            .on_conflict_do_nothing(DoNothing::target(users.id))
            .returning_columns((users.id,))
    };

    assert_eq!(add(user(1, "Joe")).optional().await.unwrap(), None);
    assert_eq!(add(user(4, "Joe")).optional().await.unwrap(), Some((4,)));
}

#[tokio::test]
async fn update_returns_the_one_updated_row() {
    let db = connect(USERS).await;
    let rename = |id| {
        db.update(users)
            .set(users.name, "Joe")
            .where_(eq(users.id, id))
            .returning()
    };

    assert_eq!(rename(1).one().await.unwrap(), user(1, "Joe"));
    assert_no_row(&rename(9).one().await.unwrap_err());
    assert_eq!(rename(9).optional().await.unwrap(), None);
}

#[tokio::test]
async fn delete_returns_the_one_deleted_row() {
    let db = connect(USERS).await;
    let remove = |id| {
        db.delete(users)
            .where_(eq(users.id, id))
            .returning_columns((users.name,))
    };

    assert_eq!(remove(3).one().await.unwrap(), ("Jane".to_owned(),));
    assert_no_row(&remove(3).one().await.unwrap_err());
    assert_eq!(remove(3).optional().await.unwrap(), None);
}

#[tokio::test]
async fn a_write_that_returned_too_many_rows_has_still_happened() {
    let db = connect(USERS).await;

    let rename = db.update(users).set(users.name, "Joe");
    let error = rename
        .where_(eq(users.name, "John"))
        .returning()
        .one()
        .await
        .unwrap_err();
    assert_two_rows(&error);
    assert_eq!(
        all_users(&db).await,
        [user(1, "Joe"), user(2, "Joe"), user(3, "Jane")]
    );

    let remove = db.delete(users).where_(eq(users.name, "Joe"));
    assert_two_rows(&remove.returning().optional().await.unwrap_err());
    assert_eq!(all_users(&db).await, [user(3, "Jane")]);
}

#[tokio::test]
async fn a_transaction_undoes_a_write_that_returned_too_many_rows() {
    let db = connect(USERS).await;

    let result: Result<User, Error> = db
        .transaction(async |tx| {
            let rename = tx.update(users).set(users.name, "Joe");
            let johns = rename.where_(eq(users.name, "John"));
            johns.returning().one().await
        })
        .await;

    assert_two_rows(&result.unwrap_err());
    assert_eq!(
        all_users(&db).await,
        [user(1, "John"), user(2, "John"), user(3, "Jane")]
    );
}

#[tokio::test]
async fn select_and_single_row_futures_are_send_for_any_database() {
    fn assert_send<F: Future + Send>(future: F) -> F {
        future
    }
    async fn rename_first<D: Session>(db: &D) -> Result<Option<User>, D::Error> {
        let first = db.select(()).from(users).where_(eq(users.id, 1));
        let found = assert_send(first.one()).await?;
        assert_send(db.select(()).from(users).all()).await?;
        let rename = db.update(users).set(users.name, "Joe");
        let renamed = rename.where_(eq(users.id, found.id)).returning();
        assert_send(renamed.optional()).await
    }
    let db = connect(USERS).await;

    let renamed = tokio::spawn(async move { rename_first(&db).await });

    assert_eq!(renamed.await.unwrap().unwrap(), Some(user(1, "Joe")));
}
