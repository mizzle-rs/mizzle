//! An update or a delete whose `where_` got an empty condition, and an upsert
//! whose `set_where` did, are refused when awaited, before they reach the
//! database (decisions #64 and #71). Drizzle runs them without the condition
//! and has no test for it, so these cases are our own.

mod unreachable_database;

use std::fmt::Debug;
use std::future::IntoFuture;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use mizzle::prelude::*;
use mizzle::{Correlated, Cte, QueryError};
use unreachable_database::UnreachableDatabase;

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
}

/// The error of a query that finishes without waiting for anything.
#[expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a query that is not refused fails the test loudly"
)]
fn refusal<T: Debug>(query: impl IntoFuture<Output = Result<T, QueryError>>) -> QueryError {
    let future = pin!(query.into_future());
    match future.poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(result) => result.unwrap_err(),
        Poll::Pending => panic!("the query waited for the database"),
    }
}

#[test]
fn update_with_an_empty_condition_is_refused() {
    let db = UnreachableDatabase;
    let query = db.update(users).set(users.name, "Jane").where_(and([]));

    assert_eq!(refusal(query.clone()), QueryError::EmptyCondition);
    assert_eq!(
        refusal(query.clone().returning()),
        QueryError::EmptyCondition
    );
    assert_eq!(
        refusal(query.returning_columns((users.id,))),
        QueryError::EmptyCondition
    );
}

#[test]
fn delete_with_an_empty_condition_is_refused() {
    let db = UnreachableDatabase;
    let query = db.delete(users).where_(and([]));

    assert_eq!(refusal(query.clone()), QueryError::EmptyCondition);
    assert_eq!(
        refusal(query.clone().returning()),
        QueryError::EmptyCondition
    );
    assert_eq!(
        refusal(query.returning_columns((users.id,))),
        QueryError::EmptyCondition
    );
}

#[test]
fn a_condition_built_only_from_empty_ones_is_empty() {
    let db = UnreachableDatabase;

    for condition in [
        or([and([])]),
        and([or([and([])]), and([])]),
        not(and([])),
        is_null(and([])),
        is_not_null(and([])),
        sql!("{}", and([])),
    ] {
        let query = db.delete(users).where_(condition);
        assert_eq!(refusal(query), QueryError::EmptyCondition);
    }
}

#[test]
fn a_condition_whose_flag_is_not_set_is_empty() {
    let db = UnreachableDatabase;
    let is_john = || eq(users.name, "John").if_(false);

    let query = db.update(users).set(users.name, "Jane").where_(is_john());
    assert_eq!(refusal(query), QueryError::EmptyCondition);
    let query = db.delete(users).where_(eq(users.id, 1)).where_(is_john());
    assert_eq!(refusal(query), QueryError::EmptyCondition);
}

#[test]
fn one_empty_condition_among_several_where_calls_is_refused() {
    let db = UnreachableDatabase;

    let empty_last = db.delete(users).where_(eq(users.id, 1)).where_(and([]));
    let empty_first = db.delete(users).where_(and([])).where_(eq(users.id, 1));
    for query in [empty_last, empty_first] {
        assert_eq!(query.to_sql().0, r#"delete from "users" where "#);
        assert_eq!(refusal(query), QueryError::EmptyCondition);
    }

    let rename = db.update(users).set(users.name, "Jane");
    let empty_last = rename.clone().where_(eq(users.id, 1)).where_(and([]));
    let empty_first = rename.where_(and([])).where_(eq(users.id, 1));
    for query in [empty_last, empty_first] {
        assert_eq!(query.to_sql().0, r#"update "users" set "name" = $1 where "#);
        assert_eq!(refusal(query), QueryError::EmptyCondition);
    }
}

#[test]
fn upsert_with_an_empty_set_where_is_refused() {
    let db = UnreachableDatabase;
    let john = PartialRow::new(users).set(users.name, "John");
    let rename = DoUpdate::target(users.id).set(users.name, "Jane");
    let query = db
        .insert(users)
        .values(&john)
        .on_conflict_do_update(rename.set_where(and([])));

    assert_eq!(refusal(query.clone()), QueryError::EmptyCondition);
    assert_eq!(
        refusal(query.clone().returning()),
        QueryError::EmptyCondition
    );
    assert_eq!(
        refusal(query.returning_columns((users.id,))),
        QueryError::EmptyCondition
    );
}

#[test]
fn one_empty_condition_among_several_set_where_calls_is_refused() {
    let db = UnreachableDatabase;
    let john = PartialRow::new(users).set(users.name, "John");
    let rename = DoUpdate::target(users.id).set(users.name, "Jane");

    let empty_last = rename.clone().set_where(eq(users.id, 1)).set_where(and([]));
    let empty_first = rename.set_where(and([])).set_where(eq(users.id, 1));
    for action in [empty_last, empty_first] {
        let query = db.insert(users).values(&john).on_conflict_do_update(action);
        assert_eq!(
            query.to_sql().0,
            r#"insert into "users" ("id", "name") values (default, $1) on conflict ("id") do update set "name" = $2 where "#
        );
        assert_eq!(refusal(query), QueryError::EmptyCondition);
    }
}

#[test]
fn upsert_of_no_rows_with_an_empty_set_where_is_refused() {
    let db = UnreachableDatabase;
    let no_rows: &[User] = &[];
    let query = db.insert(users).values(no_rows).on_conflict_do_update(
        DoUpdate::target(users.id)
            .set(users.name, "Jane")
            .set_where(and([])),
    );

    assert_eq!(refusal(query.clone()), QueryError::EmptyCondition);
    assert_eq!(refusal(query.returning()), QueryError::EmptyCondition);
}

#[test]
fn the_error_says_how_to_change_every_row() {
    assert_eq!(
        QueryError::EmptyCondition.to_string(),
        "the condition passed to `where_` or `set_where` is empty: leave the call out to change every row"
    );
}

#[derive(Debug, Table)]
#[table(name = "orders")]
struct Order {
    user_id: i32,
}

type Orders = Correlated<OrderTable, UserTable>;

/// The orders of a user of the outer query that match `filter`.
fn orders_of_user(filter: Condition<Orders>) -> Select<Orders> {
    select(())
        .from(orders)
        .correlated_with(users)
        .where_(eq(orders.user_id, users.id))
        .where_(filter)
}

// Without its filter, the subquery matches more rows, and so does the write.
#[test]
fn a_write_filtered_by_a_subquery_with_an_empty_condition_is_refused() {
    let db = UnreachableDatabase;
    let user_ids = select((orders.user_id,)).from(orders).where_(and([]));
    let without_groups = select((orders.user_id,))
        .from(orders)
        .group_by(orders.user_id)
        .having(and([]));
    let nested = select((users.id,))
        .from(users)
        .where_(in_array(users.id, user_ids.clone()));

    for condition in [
        exists(orders_of_user(and([]))),
        in_array(users.id, user_ids),
        in_array(users.id, without_groups),
        in_array(users.id, nested),
        and([eq(users.id, 1), not(exists(orders_of_user(and([]))))]),
    ] {
        let query = db.delete(users).where_(condition.clone());
        assert_eq!(query.to_sql().0, r#"delete from "users" where "#);
        assert_eq!(refusal(query), QueryError::EmptyCondition);

        let query = db.update(users).set(users.name, "Jane").where_(condition);
        assert_eq!(refusal(query), QueryError::EmptyCondition);
    }
}

#[test]
fn a_select_filtered_by_a_subquery_with_an_empty_condition_runs_without_it() {
    let (sql, _) = select(())
        .from(users)
        .where_(exists(orders_of_user(and([]))))
        .to_sql();

    assert_eq!(
        sql,
        r#"select "id", "name" from "users" where exists (select "orders"."user_id" from "orders" where "orders"."user_id" = "users"."id")"#
    );
}

#[expect(dead_code, reason = "only the derive output is used")]
#[derive(Debug, Table)]
#[table(subquery, name = "buyers")]
struct Buyer {
    user_id: i32,
}

// The subquery that got the empty condition stands in `from`, in a join and in
// the `on` of a join of the condition's subquery.
#[test]
fn a_write_filtered_through_a_subquery_in_from_with_an_empty_condition_is_refused() {
    let db = UnreachableDatabase;
    let unfiltered = || select((orders.user_id,)).from(orders).where_(and([]));
    let from_it = select((buyers.user_id,)).from(unfiltered().as_(buyers));
    let joins_it = select((orders.user_id,))
        .from(orders)
        .inner_join(unfiltered().as_(buyers), eq(buyers.user_id, orders.user_id));
    let joins_on_it = select((orders.user_id,))
        .from(orders)
        .inner_join(users, in_array(orders.user_id, unfiltered()));

    for condition in [
        in_array(users.id, from_it),
        in_array(users.id, joins_it),
        in_array(users.id, joins_on_it),
    ] {
        let query = db.delete(users).where_(condition);
        assert_eq!(refusal(query), QueryError::EmptyCondition);
    }
}

#[derive(Table)]
#[table(name = "cities")]
struct City {
    id: i32,
}

// Each row of the subquery can match a row of `users`, so without its filter
// the update changes more rows, whatever its own `where_` says.
#[test]
fn an_update_from_a_subquery_with_an_empty_condition_is_refused() {
    let db = UnreachableDatabase;
    let unfiltered = || select((orders.user_id,)).from(orders).where_(and([]));

    let from_it = db
        .update(users)
        .from(unfiltered().as_(buyers))
        .set(users.name, "Jane");
    let matching = from_it.clone().where_(eq(users.id, buyers.user_id));
    assert!(matching.to_sql().0.ends_with(r#" "buyers" where "#));
    assert_eq!(refusal(from_it), QueryError::EmptyCondition);
    assert_eq!(refusal(matching.clone()), QueryError::EmptyCondition);
    assert_eq!(refusal(matching.returning()), QueryError::EmptyCondition);

    let joins_it = db
        .update(users)
        .from(orders)
        .inner_join(unfiltered().as_(buyers), eq(buyers.user_id, orders.user_id))
        .set(users.name, "Jane")
        .where_(eq(users.id, buyers.user_id));
    assert_eq!(refusal(joins_it), QueryError::EmptyCondition);

    let in_sql = sql!(
        "(select user_id from {} where {})",
        orders,
        in_array(orders.user_id, unfiltered())
    );
    let from_sql = db
        .update(users)
        .from(in_sql.as_table(buyers))
        .set(users.name, "Jane")
        .where_(eq(users.id, buyers.user_id));
    assert_eq!(refusal(from_sql), QueryError::EmptyCondition);

    let joins_on_it = db
        .update(users)
        .from(orders)
        .inner_join(cities, in_array(orders.user_id, unfiltered()))
        .set(users.name, "Jane")
        .where_(eq(users.id, orders.user_id));
    assert_eq!(refusal(joins_on_it), QueryError::EmptyCondition);
}

// The CTE got the empty condition. Which rows it returns can decide which rows
// the write changes, so every update and delete with such a CTE is refused.
#[test]
fn an_update_or_a_delete_with_an_unfiltered_cte_is_refused() {
    let db = UnreachableDatabase;
    let unfiltered = || {
        select((orders.user_id,))
            .from(orders)
            .where_(and([]))
            .as_cte(buyers)
    };
    let is_buyer = || {
        let ids = select((buyers.user_id,)).from(cte(buyers));
        in_array(users.id, ids)
    };

    let delete_buyers = db.with([unfiltered()]).delete(users).where_(is_buyer());
    assert!(
        delete_buyers
            .to_sql()
            .0
            .ends_with(r#"delete from "users" where "#)
    );
    assert_eq!(refusal(delete_buyers.clone()), QueryError::EmptyCondition);
    assert_eq!(
        refusal(delete_buyers.returning()),
        QueryError::EmptyCondition
    );

    let update_buyers = db
        .with([unfiltered()])
        .update(users)
        .set(users.name, "Jane")
        .where_(is_buyer());
    assert_eq!(refusal(update_buyers), QueryError::EmptyCondition);

    let update_from_buyers = db
        .with([unfiltered()])
        .update(users)
        .from(cte(buyers))
        .set(users.name, "Jane")
        .where_(eq(users.id, buyers.user_id));
    assert_eq!(refusal(update_from_buyers), QueryError::EmptyCondition);

    let own_cte = with([unfiltered()])
        .select((buyers.user_id,))
        .from(cte(buyers));
    let delete_through_subquery = db.delete(users).where_(in_array(users.id, own_cte));
    assert_eq!(refusal(delete_through_subquery), QueryError::EmptyCondition);
}

// Without `set_where` the CTE decides only what an insert writes.
#[test]
fn an_upsert_with_set_where_and_an_unfiltered_cte_is_refused() {
    let db = UnreachableDatabase;
    let unfiltered = select((orders.user_id,))
        .from(orders)
        .having(and([]))
        .as_cte(buyers);
    let has_buyers = sql!("exists (select * from {})", cte(buyers));
    let jane = User {
        id: 1,
        name: "Jane".to_owned(),
    };
    let query = db
        .with([unfiltered])
        .insert(users)
        .values(&jane)
        .on_conflict_do_update(
            DoUpdate::target(users.id)
                .set(users.name, "Jane")
                .set_where(has_buyers),
        );

    assert_eq!(refusal(query.clone()), QueryError::EmptyCondition);
    assert_eq!(refusal(query.returning()), QueryError::EmptyCondition);
}

struct Written;

impl Alias for Written {
    const NAME: &'static str = "written";
}

/// Every way to read from a database after `write`, refused.
fn assert_every_query_after_is_refused(write: &Cte) {
    let db = UnreachableDatabase;
    let jane = User {
        id: 1,
        name: "Jane".to_owned(),
    };
    let no_rows: &[User] = &[];
    let after = || db.with([write.clone()]);
    let everyone = || after().select(()).from(users);
    let ids = after().select((users.id,)).from(users);

    assert_eq!(refusal(everyone().all()), QueryError::EmptyCondition);
    assert_eq!(refusal(everyone().one()), QueryError::EmptyCondition);
    assert_eq!(refusal(everyone().optional()), QueryError::EmptyCondition);
    assert_eq!(refusal(ids.all()), QueryError::EmptyCondition);
    assert_eq!(
        refusal(after().insert(users).values(&jane)),
        QueryError::EmptyCondition
    );
    assert_eq!(
        refusal(after().insert(users).values(no_rows).returning()),
        QueryError::EmptyCondition
    );
    assert_eq!(
        refusal(after().update(users).set(users.name, "Jane")),
        QueryError::EmptyCondition
    );
    assert_eq!(
        refusal(after().delete(users).where_(eq(users.id, 1))),
        QueryError::EmptyCondition
    );
}

// The write runs whatever query follows it, so a select is refused too.
#[test]
fn a_query_after_a_write_with_an_empty_condition_is_refused() {
    let written = users.cte_alias::<Written>();
    let jane = User {
        id: 1,
        name: "Jane".to_owned(),
    };
    let upsert = insert(users).values(&jane).on_conflict_do_update(
        DoUpdate::target(users.id)
            .set(users.name, "Jane")
            .set_where(and([])),
    );
    let rename = update(users).set(users.name, "Jane").where_(and([]));

    for write in [
        delete(users).where_(and([])).as_cte(Written),
        delete(users).where_(and([])).returning().as_cte(written),
        rename.clone().as_cte(Written),
        rename.returning().as_cte(written),
        upsert.clone().as_cte(Written),
        upsert.returning().as_cte(written),
    ] {
        assert_every_query_after_is_refused(&write);
    }
}

// The write reads another CTE, which got the empty condition.
#[test]
fn a_query_after_a_write_beside_an_unfiltered_cte_is_refused() {
    let db = UnreachableDatabase;
    let unfiltered = select((orders.user_id,))
        .from(orders)
        .where_(and([]))
        .as_cte(buyers);
    let ids = select((buyers.user_id,)).from(cte(buyers));
    let delete_buyers = delete(users).where_(in_array(users.id, ids));

    let query = db
        .with([unfiltered, delete_buyers.as_cte(Written)])
        .select(())
        .from(orders);
    assert_eq!(refusal(query.all()), QueryError::EmptyCondition);
}

// Each side counts: with one filter missing, a union has too many rows.
#[test]
fn a_write_with_an_unfiltered_side_of_a_set_operator_is_refused() {
    let db = UnreachableDatabase;
    let buyer_ids = || select((orders.user_id,)).from(orders);
    let unfiltered = || buyer_ids().where_(and([]));

    for ids in [
        unfiltered().union(buyer_ids()),
        buyer_ids().union(unfiltered()),
        buyer_ids().union(buyer_ids().union(unfiltered())),
    ] {
        let query = db.delete(users).where_(in_array(users.id, ids.clone()));
        assert_eq!(refusal(query), QueryError::EmptyCondition);

        let query = db
            .with([ids.as_cte(buyers)])
            .update(users)
            .set(users.name, "Jane");
        assert_eq!(refusal(query), QueryError::EmptyCondition);
    }
}

// Only its words tell what a `sql!` query does.
#[test]
fn a_sql_write_as_a_cte_with_an_unfiltered_subquery_is_refused() {
    let written = users.cte_alias::<Written>();
    let buyer_ids = || select((orders.user_id,)).from(orders).where_(and([]));
    let is_buyer = || in_array(users.id, buyer_ids());

    for write in [
        sql!("delete from {} where {} returning *", users, is_buyer()),
        sql!("UPDATE {} SET name = 'Jane' WHERE {}", users, is_buyer()),
        sql!(
            "merge into {} using orders on {} when matched then delete",
            users,
            is_buyer()
        ),
        sql!(
            "insert into archive select * from {} where {}",
            users,
            is_buyer()
        ),
    ] {
        assert_every_query_after_is_refused(&write.as_cte(written));
    }
}

#[test]
fn a_sql_write_with_an_unfiltered_subquery_is_not_executed() {
    let db = UnreachableDatabase;
    let is_buyer = || {
        let buyer_ids = select((orders.user_id,)).from(orders);
        in_array(users.id, buyer_ids.where_(and([])))
    };
    let delete_buyers = || sql!("delete from {} where {} returning id", users, is_buyer());

    assert_eq!(
        refusal(db.execute(delete_buyers())),
        QueryError::EmptyCondition
    );
    assert_eq!(
        refusal(db.execute(delete_buyers()).rows::<(i32,)>()),
        QueryError::EmptyCondition
    );
}

#[test]
fn a_sql_delete_beside_an_unfiltered_cte_is_refused() {
    let db = UnreachableDatabase;
    let unfiltered = select((orders.user_id,))
        .from(orders)
        .where_(and([]))
        .as_cte(buyers);
    let delete_buyers = sql!(
        "delete from {} using {} where {} = {}",
        users,
        cte(buyers),
        users.id,
        buyers.user_id
    );

    let query = db
        .with([
            unfiltered,
            delete_buyers.as_cte(users.cte_alias::<Written>()),
        ])
        .select(())
        .from(orders);
    assert_eq!(refusal(query.all()), QueryError::EmptyCondition);
}

#[test]
fn a_write_filtered_through_an_unfiltered_lateral_join_is_refused() {
    let db = UnreachableDatabase;
    let unfiltered = select((orders.user_id,))
        .from(orders)
        .correlated_with(cities)
        .where_(and([]));
    let user_ids = select((buyers.user_id,))
        .from(cities)
        .cross_join_lateral(unfiltered.as_(buyers));

    let query = db.delete(users).where_(in_array(users.id, user_ids));
    assert_eq!(refusal(query), QueryError::EmptyCondition);
}

/// The id of one user, whichever the database returns, because the filter is
/// missing.
fn unfiltered_id() -> Select<UserTable, (), (Column<UserTable, i32>,)> {
    select((users.id,)).from(users).where_(and([]))
}

// The value decides which rows match, wherever it stands in the subquery.
#[test]
fn a_write_compared_with_an_unfiltered_value_is_refused() {
    let db = UnreachableDatabase;
    let ids = || select((users.id,)).from(users);
    let lists_it = select((unfiltered_id().as_value(),)).from(orders);
    let sorts_by_it = ids()
        .order_by(sql!(bool, "{} = {}", users.id, unfiltered_id().as_value()))
        .limit(1);
    let groups_by_it = ids().group_by((users.id, unfiltered_id().as_value()));
    let distinct_on_it = ids().distinct_on(unfiltered_id().as_value());

    for condition in [
        eq(users.id, unfiltered_id()),
        eq(unfiltered_id().as_value(), Some(1)),
        eq(users.id, lists_it),
        eq(users.id, sorts_by_it),
        in_array(users.id, groups_by_it),
        in_array(users.id, distinct_on_it),
        gt(db.count(users).where_(and([])).as_value(), 1),
    ] {
        let query = db.delete(users).where_(condition);
        assert_eq!(refusal(query), QueryError::EmptyCondition);
    }
}

// The right rows would get the wrong value.
#[test]
fn an_update_that_writes_an_unfiltered_value_is_refused() {
    let db = UnreachableDatabase;
    let unfiltered_name = || {
        let names = select((users.name,)).from(users);
        sql!(String, "coalesce({}, '')", names.where_(and([])).as_value())
    };

    let first_set = db
        .update(users)
        .set(users.name, unfiltered_name())
        .where_(eq(users.id, 1));
    assert_eq!(refusal(first_set), QueryError::EmptyCondition);

    let second_set = db
        .update(users)
        .set(users.id, 2)
        .where_(eq(users.id, 1))
        .set(users.name, unfiltered_name());
    assert_eq!(refusal(second_set), QueryError::EmptyCondition);
}

fn unfiltered_editor() -> Expr<String, ProfileTable> {
    let names = select((users.name,)).from(users).where_(and([]));
    sql!("coalesce({}, '')", names.as_value())
}

#[derive(Debug, Table)]
#[table(name = "profiles")]
struct Profile {
    id: i32,
    #[column(on_update_fn = unfiltered_editor)]
    edited_by: String,
}

#[test]
fn an_update_whose_function_gives_an_unfiltered_value_is_refused() {
    let db = UnreachableDatabase;
    let query = db
        .update(profiles)
        .set(profiles.id, 2)
        .where_(eq(profiles.id, 1));

    assert_eq!(refusal(query.clone()), QueryError::EmptyCondition);
    assert_eq!(refusal(query.returning()), QueryError::EmptyCondition);
}

/// The insert that copies `query` into `users`.
fn copy_users(query: Select<UserTable, ()>) -> Insert<UserTable, &'static UnreachableDatabase> {
    UnreachableDatabase.insert(users).select(query)
}

// The query decides which rows are written, so a missing filter writes too
// many of them.
#[test]
fn an_insert_of_a_query_with_an_empty_condition_is_refused() {
    let everyone = || select(()).from(users).where_(and([]));

    assert_eq!(refusal(copy_users(everyone())), QueryError::EmptyCondition);
    assert_eq!(
        refusal(copy_users(everyone()).returning()),
        QueryError::EmptyCondition
    );

    let buyer_ids = select((orders.user_id,)).from(orders).where_(and([]));
    let every_buyer = select(()).from(users).where_(in_array(users.id, buyer_ids));
    assert_eq!(refusal(copy_users(every_buyer)), QueryError::EmptyCondition);
}

#[test]
fn an_insert_of_a_sql_query_with_an_unfiltered_subquery_is_refused() {
    let db = UnreachableDatabase;
    let buyer_ids = select((orders.user_id,)).from(orders).where_(and([]));
    let query = sql!(
        "select * from {} where {}",
        users,
        in_array(users.id, buyer_ids)
    );

    assert_eq!(
        refusal(db.insert(users).select(query)),
        QueryError::EmptyCondition
    );
}

#[test]
fn an_insert_of_a_query_after_an_unfiltered_cte_is_refused() {
    let db = UnreachableDatabase;
    let everyone = users.cte_alias::<Written>();
    let unfiltered = select(()).from(users).where_(and([])).as_cte(everyone);

    let query = db
        .with([unfiltered])
        .insert(users)
        .select(select(()).from(cte(everyone)));
    assert_eq!(refusal(query), QueryError::EmptyCondition);
}

#[test]
fn a_query_after_an_insert_of_an_unfiltered_query_is_refused() {
    let copy = insert(users).select(select(()).from(users).where_(and([])));

    assert_every_query_after_is_refused(&copy.clone().as_cte(Written));
    let written = users.cte_alias::<Written>();
    assert_every_query_after_is_refused(&copy.returning().as_cte(written));
}

// The row that exists, or the new one, would get the wrong value.
#[test]
fn an_insert_or_an_upsert_that_writes_an_unfiltered_value_is_refused() {
    let db = UnreachableDatabase;
    let unfiltered_name = || {
        let names = select((users.name,)).from(users);
        sql!(String, "coalesce({}, '')", names.where_(and([])).as_value())
    };
    let john = User {
        id: 1,
        name: "John".to_owned(),
    };

    let upsert = db
        .insert(users)
        .values(&john)
        .on_conflict_do_update(DoUpdate::target(users.id).set(users.name, unfiltered_name()));
    assert_eq!(refusal(upsert.clone()), QueryError::EmptyCondition);
    assert_eq!(refusal(upsert.returning()), QueryError::EmptyCondition);

    let row = PartialRow::new(users)
        .set(users.id, 1)
        .set(users.name, unfiltered_name());
    let new_row = db.insert(users).values(&row);
    assert_eq!(refusal(new_row), QueryError::EmptyCondition);

    assert_every_query_after_is_refused(&insert(users).values(&row).as_cte(Written));
}

#[test]
fn an_insert_after_an_unfiltered_cte_is_refused() {
    let db = UnreachableDatabase;
    let everyone = users.cte_alias::<Written>();
    let unfiltered = || select(()).from(users).where_(and([])).as_cte(everyone);
    let john = User {
        id: 1,
        name: "John".to_owned(),
    };
    let any_name = sql!("(select max(name) from {})", cte(everyone));

    let upsert = db
        .with([unfiltered()])
        .insert(users)
        .values(&john)
        .on_conflict_do_update(DoUpdate::target(users.id).set(users.name, any_name));
    assert_eq!(refusal(upsert), QueryError::EmptyCondition);

    let written = insert(users).values(&john).as_cte(Written);
    let query = db.with([unfiltered(), written]).select(()).from(users);
    assert_eq!(refusal(query.all()), QueryError::EmptyCondition);
}
