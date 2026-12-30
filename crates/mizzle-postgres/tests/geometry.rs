//! `point` and `line` columns on Postgres. Setup and isolation are described
//! in `common/mod.rs`.

mod common;

use common::{assert_postgres_error, connect};
use mizzle::prelude::*;
use mizzle::{Line, Point};

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "places")]
struct Place {
    id: i32,
    position: Point,
    border: Option<Line>,
    path: Vec<Option<Point>>,
}

const CREATE_PLACES: &str = "create temporary table places (
    id integer primary key,
    position point not null,
    border line,
    path point[] not null
);";

fn place(id: i32, position: Point) -> Place {
    Place {
        id,
        position,
        border: None,
        path: vec![],
    }
}

const ORIGIN: Point = Point { x: 0.0, y: 0.0 };

#[tokio::test]
async fn points_and_lines_round_trip() {
    let db = connect(CREATE_PLACES).await;
    let rows = [
        Place {
            border: Some(Line {
                a: 0.1,
                b: -1.0,
                c: f64::INFINITY,
            }),
            path: vec![Some(ORIGIN), None],
            ..place(1, Point { x: 24.5, y: -49.6 })
        },
        place(
            2,
            Point {
                x: f64::MIN,
                y: 5e-324,
            },
        ),
    ];

    let inserted = db.insert(places).values(&rows).returning().await.unwrap();
    let selected = db.select(()).from(places).all().await.unwrap();

    assert_eq!(inserted, rows);
    assert_eq!(selected, rows);
}

#[tokio::test]
async fn postgres_reads_the_numbers_in_order() {
    let db = connect("").await;
    let point = Point { x: 1.0, y: 2.0 };
    let line = Line {
        a: 1.0,
        b: 2.0,
        c: 3.0,
    };

    let text: Vec<(String, String)> = db
        .execute(sql!("select {}::point::text, {}::line::text", point, line))
        .rows()
        .await
        .unwrap();

    assert_eq!(text, [("(1,2)".to_owned(), "{1,2,3}".to_owned())]);
}

#[tokio::test]
async fn points_compare_and_sort_with_sql() {
    let db = connect(CREATE_PLACES).await;
    let near = place(1, Point { x: 1.0, y: 1.0 });
    let far = place(2, Point { x: 9.0, y: 9.0 });
    db.insert(places)
        .values(&[far.clone(), near.clone()])
        .await
        .unwrap();

    // The doc of `Point` promises these two operators.
    let same = db
        .select(())
        .from(places)
        .where_(sql!("{} ~= {}", places.position, far.position))
        .all()
        .await
        .unwrap();
    assert_eq!(same, std::slice::from_ref(&far));

    let by_distance = db
        .select(())
        .from(places)
        .order_by(sql!(f64, "{} <-> {}", places.position, ORIGIN))
        .all()
        .await
        .unwrap();
    assert_eq!(by_distance, [near, far]);
}

#[tokio::test]
async fn a_line_without_a_direction_is_a_postgres_error() {
    let db = connect(CREATE_PLACES).await;
    let row = Place {
        border: Some(Line {
            a: 0.0,
            b: 0.0,
            c: 1.0,
        }),
        ..place(1, ORIGIN)
    };

    let error = db.insert(places).values(&row).await.unwrap_err();

    assert_postgres_error(error, "invalid line specification");
}
