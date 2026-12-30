//! A query with more parameters than Postgres takes is refused before it
//! reaches the database. `mizzle-postgres` has a test of the same name, which
//! runs the longest query that Postgres takes.

mod unreachable_database;

use std::fmt::Debug;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use mizzle::QueryError;
use mizzle::prelude::*;
use unreachable_database::UnreachableDatabase;

const MAX_PARAMETERS: usize = 65_535;

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "cities")]
struct City {
    id: i32,
    name: String,
}

/// Fails unless running the query is refused because it has `count` parameters.
#[track_caller]
fn assert_refused<T: Debug + PartialEq>(
    query: impl Future<Output = Result<T, QueryError>>,
    count: usize,
) {
    let result = pin!(query).poll(&mut Context::from_waker(Waker::noop()));
    assert_eq!(
        result,
        Poll::Ready(Err(QueryError::TooManyParameters { count }))
    );
}

fn too_many_ids() -> Condition<CityTable> {
    in_array(cities.id, vec![1; MAX_PARAMETERS + 1])
}

#[test]
fn every_kind_of_query_is_refused() {
    let db = UnreachableDatabase;
    let count = MAX_PARAMETERS + 1;

    let select = db.select(()).from(cities).where_(too_many_ids());
    assert_refused(select.all(), count);
    let update = db.update(cities).set(cities.name, "Paris");
    assert_refused(update.where_(too_many_ids()).into_future(), count + 1);
    let delete = db.delete(cities).where_(too_many_ids());
    assert_refused(delete.into_future(), count);
    let ids = vec![1; count];
    let by_hand = sql!(
        "select * from {} where {}",
        cities,
        in_array(cities.id, ids)
    );
    assert_refused(db.execute(by_hand).into_future(), count);
}

#[test]
fn an_insert_counts_every_value() {
    let paris = City {
        id: 1,
        name: "Paris".to_owned(),
    };
    let rows = vec![paris; 40_000];

    let insert = UnreachableDatabase.insert(cities).values(&rows);

    assert_refused(insert.into_future(), 80_000);
}

#[test]
fn a_prepared_query_is_refused_by_each_run() {
    let prepared: Prepared<(), _> = select(()).from(cities).where_(too_many_ids()).prepare();

    for _ in 0..2 {
        let run = prepared.execute(&UnreachableDatabase, ());
        assert_refused(run, MAX_PARAMETERS + 1);
    }
}

#[test]
fn the_message_has_both_numbers() {
    assert_eq!(
        QueryError::TooManyParameters { count: 80_000 }.to_string(),
        "the query has 80000 parameters, and Postgres takes at most 65535: \
         split its list into several queries, or send the list as one array"
    );
}
