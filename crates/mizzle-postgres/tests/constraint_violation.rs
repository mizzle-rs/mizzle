//! Asking an error which constraint a write broke, on a pool and in a
//! transaction. Setup and isolation are described in `common/mod.rs`.

mod common;

use common::connect;
use mizzle::prelude::*;
use mizzle_postgres::Error;

#[derive(Debug, PartialEq, Table)]
#[table(name = "users")]
struct User {
    #[column(primary_key)]
    id: i32,
    email: String,
    age: i32,
}

#[derive(Debug, Table)]
#[table(name = "orders")]
struct Order {
    #[column(primary_key)]
    id: i32,
    user_id: i32,
}

/// The constraints have the names that Postgres gives them, such as
/// `users_email_key`. The user 1 has an order.
const CREATE_USERS_AND_ORDERS: &str = "
    create temporary table users (
        id integer primary key,
        email text not null unique,
        age integer not null check (age >= 18));
    create temporary table orders (
        id integer primary key,
        user_id integer not null references users);
    insert into users values (1, 'ada@example.com', 36);
    insert into orders values (1, 1);";

fn user(id: i32, email: &str) -> User {
    User {
        id,
        email: email.to_owned(),
        age: 36,
    }
}

#[tokio::test]
async fn a_unique_violation_names_its_constraint() {
    let db = connect(CREATE_USERS_AND_ORDERS).await;

    let taken_email = user(2, "ada@example.com");
    let error = db.insert(users).values(&taken_email).await.unwrap_err();

    assert!(error.is_unique_violation("users_email_key"));
    assert!(!error.is_unique_violation("users_pkey"));
    assert!(!error.is_foreign_key_violation("users_email_key"));
    assert!(!error.is_check_violation("users_email_key"));
}

#[tokio::test]
async fn a_taken_primary_key_is_a_unique_violation() {
    let db = connect(CREATE_USERS_AND_ORDERS).await;

    let taken_id = user(1, "grace@example.com");
    let error = db.insert(users).values(&taken_id).await.unwrap_err();

    assert!(error.is_unique_violation("users_pkey"));
}

/// Postgres has no constraint for an index from `create unique index`, and
/// reports the name of the index.
#[tokio::test]
async fn a_unique_index_is_found_by_its_name() {
    let db = connect(CREATE_USERS_AND_ORDERS).await;
    db.execute_raw(
        "create unique index users_lower_email on users (lower(email))",
        &[],
    )
    .await
    .unwrap();

    let same_email = user(2, "ADA@example.com");
    let error = db.insert(users).values(&same_email).await.unwrap_err();

    assert!(error.is_unique_violation("users_lower_email"));
}

#[tokio::test]
async fn a_foreign_key_violation_comes_from_either_table() {
    let db = connect(CREATE_USERS_AND_ORDERS).await;

    let order_of_nobody = Order { id: 2, user_id: 9 };
    let missing_user = db.insert(orders).values(&order_of_nobody).await;
    let still_referenced = db.delete(users).where_(eq(users.id, 1)).await;

    for error in [missing_user.unwrap_err(), still_referenced.unwrap_err()] {
        assert!(error.is_foreign_key_violation("orders_user_id_fkey"));
        assert!(!error.is_foreign_key_violation("orders_pkey"));
        assert!(!error.is_unique_violation("orders_user_id_fkey"));
    }
}

/// Since version 18, Postgres reports an `on delete restrict` key with a code
/// of its own. The tests run on 17, so this one raises that error itself.
#[tokio::test]
async fn a_restrict_violation_is_a_foreign_key_violation() {
    let db = connect("").await;

    let error = db
        .execute_raw(
            "do $$ begin
                 raise exception using errcode = '23001', constraint = 'orders_user_id_fkey';
             end $$",
            &[],
        )
        .await
        .unwrap_err();

    assert!(error.is_foreign_key_violation("orders_user_id_fkey"));
}

#[tokio::test]
async fn a_check_violation_names_its_constraint() {
    let db = connect(CREATE_USERS_AND_ORDERS).await;

    let update = db.update(users).set(users.age, 17);
    let error = update.await.unwrap_err();

    assert!(error.is_check_violation("users_age_check"));
    assert!(!error.is_check_violation("users_email_check"));
    assert!(!error.is_unique_violation("users_age_check"));
}

#[tokio::test]
async fn the_check_of_a_domain_is_a_check_violation() {
    let db =
        connect("create domain pg_temp.adult_age as integer constraint adult check (value >= 18)")
            .await;

    let too_young = sql!("select {}::pg_temp.adult_age", 17);
    let error = db.execute(too_young).await.unwrap_err();

    assert!(error.is_check_violation("adult"), "{error:?}");
}

#[tokio::test]
async fn an_error_without_a_constraint_is_no_violation() {
    let db = connect(CREATE_USERS_AND_ORDERS).await;

    let from_postgres = db.execute_raw("select 1 / 0", &[]).await.unwrap_err();
    let from_the_query_builder = db.delete(users).where_(and([])).await.unwrap_err();

    for error in [from_postgres, from_the_query_builder] {
        assert!(!error.is_unique_violation("users_email_key"));
        assert!(!error.is_foreign_key_violation("orders_user_id_fkey"));
        assert!(!error.is_check_violation("users_age_check"));
    }
}

#[tokio::test]
async fn a_transaction_goes_on_after_a_violation_in_a_nested_one() {
    let db = connect(CREATE_USERS_AND_ORDERS).await;

    let mut tx = db.begin().await.unwrap();
    let error: Error = tx
        .transaction(async |nested| {
            let taken_email = user(2, "ada@example.com");
            nested.insert(users).values(&taken_email).await
        })
        .await
        .unwrap_err();
    assert!(error.is_unique_violation("users_email_key"));
    let grace = user(2, "grace@example.com");
    tx.insert(users).values(&grace).await.unwrap();
    tx.commit().await.unwrap();

    let saved = db
        .select(())
        .from(users)
        .where_(eq(users.id, 2))
        .one()
        .await;
    assert_eq!(saved.unwrap(), grace);
}

/// Postgres checks a deferred constraint at the end of the transaction.
#[tokio::test]
async fn a_deferred_constraint_fails_the_commit() {
    let db = connect(CREATE_USERS_AND_ORDERS).await;
    db.execute_raw(
        "alter table orders alter constraint orders_user_id_fkey
             deferrable initially deferred",
        &[],
    )
    .await
    .unwrap();

    let tx = db.begin().await.unwrap();
    let order_of_nobody = Order { id: 2, user_id: 9 };
    tx.insert(orders).values(&order_of_nobody).await.unwrap();
    let error = tx.commit().await.unwrap_err();

    assert!(error.is_foreign_key_violation("orders_user_id_fkey"));
}
