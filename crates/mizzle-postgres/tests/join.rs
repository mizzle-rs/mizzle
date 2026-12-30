//! Joins that run on Postgres and decode each row into a tuple of structs,
//! with `None` for a table an outer join left empty. Setup and
//! isolation are described in `common/mod.rs`.

mod common;

use common::{connect, decode_error};
use mizzle::FromValueError;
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

#[derive(Debug, PartialEq, Table)]
#[table(name = "pets")]
struct Pet {
    id: i32,
    name: String,
    owner_id: Option<i32>,
}

/// John lives in Paris, Jane has no city, and nobody lives in London.
/// John owns Rex, and Tom has no owner.
const SETUP: &str = "
    create temporary table cities (id integer primary key, name text not null);
    create temporary table users (id integer primary key, name text not null, city_id integer);
    create temporary table pets (id integer primary key, name text not null, owner_id integer);
    insert into cities values (1, 'Paris'), (2, 'London');
    insert into users values (1, 'John', 1), (2, 'Jane', null);
    insert into pets values (1, 'Rex', 1), (2, 'Tom', null);
";

fn john() -> User {
    User {
        id: 1,
        name: "John".to_owned(),
        city_id: Some(1),
    }
}

fn jane() -> User {
    User {
        id: 2,
        name: "Jane".to_owned(),
        city_id: None,
    }
}

fn city(id: i32, name: &str) -> City {
    City {
        id,
        name: name.to_owned(),
    }
}

fn pet(id: i32, name: &str, owner_id: Option<i32>) -> Pet {
    Pet {
        id,
        name: name.to_owned(),
        owner_id,
    }
}

#[tokio::test]
async fn inner_join_returns_only_matched_pairs() {
    let db = connect(SETUP).await;

    let rows = db
        .select(())
        .from(users)
        .inner_join(cities, eq(users.city_id, cities.id))
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [(john(), city(1, "Paris"))]);
}

#[tokio::test]
async fn left_join_returns_none_for_a_missing_joined_row() {
    let db = connect(SETUP).await;

    let rows = db
        .select(())
        .from(users)
        .left_join(cities, eq(users.city_id, cities.id))
        .order_by(users.id)
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [(john(), Some(city(1, "Paris"))), (jane(), None)]);
}

#[tokio::test]
async fn right_join_returns_none_for_a_missing_from_row() {
    let db = connect(SETUP).await;

    let rows = db
        .select(())
        .from(users)
        .right_join(cities, eq(users.city_id, cities.id))
        .order_by(asc(cities.id))
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [(Some(john()), city(1, "Paris")), (None, city(2, "London"))]
    );
}

#[tokio::test]
async fn full_join_returns_none_on_either_side() {
    let db = connect(SETUP).await;

    let rows = db
        .select(())
        .from(users)
        .full_join(cities, eq(users.city_id, cities.id))
        .order_by(users.id)
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [
            (Some(john()), Some(city(1, "Paris"))),
            (Some(jane()), None),
            (None, Some(city(2, "London"))),
        ]
    );
}

#[tokio::test]
async fn a_third_table_joins_onto_a_left_join() {
    let db = connect(SETUP).await;

    let rows = db
        .select(())
        .from(users)
        .left_join(cities, eq(users.city_id, cities.id))
        .left_join(pets, eq(pets.owner_id, users.id))
        .order_by(users.id)
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [
            (john(), Some(city(1, "Paris")), Some(pet(1, "Rex", Some(1)))),
            (jane(), None, None),
        ]
    );
}

#[tokio::test]
async fn a_right_join_makes_every_earlier_table_optional() {
    let db = connect(SETUP).await;

    let rows = db
        .select(())
        .from(users)
        .left_join(cities, eq(users.city_id, cities.id))
        .right_join(pets, eq(pets.owner_id, users.id))
        .order_by(asc(pets.id))
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [
            (Some(john()), Some(city(1, "Paris")), pet(1, "Rex", Some(1))),
            (None, None, pet(2, "Tom", None)),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "cities", ident = cities_with_bigint_id)]
struct CityWithBigintId {
    id: i64,
    name: String,
}

#[tokio::test]
async fn a_joined_column_that_does_not_decode_is_a_decode_error() {
    let db = connect(SETUP).await;

    let error = db
        .select(())
        .from(users)
        .left_join(cities_with_bigint_id, eq(users.id, users.id))
        .all()
        .await
        .unwrap_err();

    let error = decode_error(error);
    assert_eq!(error.column(), "id");
    assert_eq!(
        error.reason(),
        &FromValueError::WrongType {
            expected: "bigint",
            found: "integer"
        }
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "join_shop", name = "members", ident = shop_members)]
struct ShopMember {
    id: i32,
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "join_crm", name = "members", ident = crm_members)]
struct CrmMember {
    id: i32,
}

/// The schemas live in a transaction that never commits.
#[tokio::test]
async fn tables_of_the_same_name_in_two_schemas_join_without_an_alias() {
    let db = connect(
        "begin;
        create schema join_shop;
        create schema join_crm;
        create table join_shop.members (id integer primary key);
        create table join_crm.members (id integer primary key);
        insert into join_shop.members values (1), (2);
        insert into join_crm.members values (2);",
    )
    .await;

    let rows = db
        .select(())
        .from(shop_members)
        .left_join(crm_members, eq(shop_members.id, crm_members.id))
        .order_by(shop_members.id)
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [
            (ShopMember { id: 1 }, None),
            (ShopMember { id: 2 }, Some(CrmMember { id: 2 })),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "steps")]
struct Step {
    id: i32,
    previous: Option<i32>,
}

macro_rules! step_aliases {
    ($($alias:ident $name:literal),+) => {
        $(
            struct $alias;

            impl Alias for $alias {
                const NAME: &'static str = $name;
            }
        )+
    };
}

step_aliases!(
    Step1 "step1",
    Step2 "step2",
    Step3 "step3",
    Step4 "step4",
    Step5 "step5",
    Step6 "step6",
    Step7 "step7",
    Step8 "step8",
    Step9 "step9",
    Step10 "step10",
    Step11 "step11",
    Step12 "step12",
    Step13 "step13",
    Step14 "step14",
    Step15 "step15",
    Step16 "step16"
);

/// Fifteen steps in a row, so the sixteenth table of the join finds none.
#[tokio::test]
async fn sixteen_joined_tables_decode_in_order() {
    let db = connect(
        "create temporary table steps (id integer primary key, previous integer);
         insert into steps select n, nullif(n - 1, 0) from generate_series(1, 15) n;",
    )
    .await;
    let step1 = steps.alias::<Step1>();
    let step2 = steps.alias::<Step2>();
    let step3 = steps.alias::<Step3>();
    let step4 = steps.alias::<Step4>();
    let step5 = steps.alias::<Step5>();
    let step6 = steps.alias::<Step6>();
    let step7 = steps.alias::<Step7>();
    let step8 = steps.alias::<Step8>();
    let step9 = steps.alias::<Step9>();
    let step10 = steps.alias::<Step10>();
    let step11 = steps.alias::<Step11>();
    let step12 = steps.alias::<Step12>();
    let step13 = steps.alias::<Step13>();
    let step14 = steps.alias::<Step14>();
    let step15 = steps.alias::<Step15>();
    let step16 = steps.alias::<Step16>();

    let row = db
        .select(())
        .from(step1)
        .left_join(step2, eq(step2.previous, step1.id))
        .left_join(step3, eq(step3.previous, step2.id))
        .left_join(step4, eq(step4.previous, step3.id))
        .left_join(step5, eq(step5.previous, step4.id))
        .left_join(step6, eq(step6.previous, step5.id))
        .left_join(step7, eq(step7.previous, step6.id))
        .left_join(step8, eq(step8.previous, step7.id))
        .left_join(step9, eq(step9.previous, step8.id))
        .left_join(step10, eq(step10.previous, step9.id))
        .left_join(step11, eq(step11.previous, step10.id))
        .left_join(step12, eq(step12.previous, step11.id))
        .left_join(step13, eq(step13.previous, step12.id))
        .left_join(step14, eq(step14.previous, step13.id))
        .left_join(step15, eq(step15.previous, step14.id))
        .left_join(step16, eq(step16.previous, step15.id))
        .where_(eq(step1.id, 1))
        .one()
        .await
        .unwrap();

    // std's `Debug` and `PartialEq` stop at tuples of twelve.
    let (first, second, _, _, _, _, _, _, ninth, _, _, _, _, _, fifteenth, sixteenth) = row;
    let step = |id| Step {
        id,
        previous: Some(id - 1),
    };
    assert_eq!(
        first,
        Step {
            id: 1,
            previous: None
        }
    );
    assert_eq!(second, Some(step(2)));
    assert_eq!(ninth, Some(step(9)));
    assert_eq!(fifteenth, Some(step(15)));
    assert_eq!(sixteenth, None);
}
