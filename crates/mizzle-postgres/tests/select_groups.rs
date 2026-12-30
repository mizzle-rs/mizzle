//! Groups and whole tables in a column list, run on Postgres. The
//! ported Drizzle cases are in `common_pt1.rs` and `common_pt2.rs`. Setup and
//! isolation are described in `common/mod.rs`.

mod common;

use std::sync::Arc;

use common::connect;
use mizzle::prelude::*;

#[derive(Debug, PartialEq, Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
    city_id: Option<i32>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "cities")]
struct City {
    id: i32,
    name: String,
}

/// John lives in Paris, Jane has no city, and nobody lives in London.
const SETUP: &str = "
    create temporary table cities (id integer primary key, name text not null);
    create temporary table users (id integer primary key, name text not null, city_id integer);
    insert into cities values (1, 'Paris'), (2, 'London');
    insert into users values (1, 'John', 1), (2, 'Jane', null);
";

#[tokio::test]
async fn fields_after_an_empty_group_and_table_read_their_own_columns() {
    let db = connect(SETUP).await;

    let rows = db
        .select((cities, (cities.id, cities.name), users.name, users))
        .from(users)
        .left_join(cities, eq(users.city_id, cities.id))
        .order_by(users.id)
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [
            (
                Some(City {
                    id: 1,
                    name: "Paris".to_owned(),
                }),
                Some((1, "Paris".to_owned())),
                "John".to_owned(),
                User {
                    id: 1,
                    name: "John".to_owned(),
                    city_id: Some(1),
                },
            ),
            (
                None,
                None,
                "Jane".to_owned(),
                User {
                    id: 2,
                    name: "Jane".to_owned(),
                    city_id: None,
                },
            ),
        ]
    );
}

#[tokio::test]
async fn a_full_join_reads_the_group_of_either_side_as_none() {
    let db = connect(SETUP).await;

    let rows = db
        .select(((users.name,), (cities.name,)))
        .from(users)
        .full_join(cities, eq(users.city_id, cities.id))
        .order_by((users.id, cities.id))
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [
            (Some(("John".to_owned(),)), Some(("Paris".to_owned(),))),
            (Some(("Jane".to_owned(),)), None),
            (None, Some(("London".to_owned(),))),
        ]
    );
}

#[tokio::test]
async fn one_returns_a_row_with_a_group_in_a_spawned_task() {
    let db = Arc::new(connect(SETUP).await);

    let row = tokio::spawn(async move {
        db.select(((cities.id, cities.name), cities))
            .from(cities)
            .where_(eq(cities.id, 2))
            .one()
            .await
    })
    .await
    .unwrap()
    .unwrap();

    let london = City {
        id: 2,
        name: "London".to_owned(),
    };
    assert_eq!(row, ((2, "London".to_owned()), london));
}
