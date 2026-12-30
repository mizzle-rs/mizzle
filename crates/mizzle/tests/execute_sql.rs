//! A query written in `sql!` and run with `execute`: its SQL, and how its rows
//! are read. A struct reads its columns by name, as Drizzle's mode `objects`,
//! and a tuple reads them by position, as the mode `arrays`.

use std::fmt::Debug;
use std::future::IntoFuture;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use mizzle::prelude::*;
use mizzle::{DatabaseRow, DecodeError, ExecuteRows, FromRow, ParamRef, QueryError, RowStream};

#[derive(Debug, PartialEq, Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
    #[column(name = "mail")]
    email: String,
}

/// A row held in memory: the name and the value of each column.
#[derive(Clone)]
struct NamedValues(Vec<(&'static str, ValueRef<'static>)>);

impl DatabaseRow for NamedValues {
    fn value(&self, index: usize) -> Result<ValueRef<'_>, FromValueError> {
        self.0
            .get(index)
            .map(|(_, value)| *value)
            .ok_or_else(|| FromValueError::Invalid(format!("no column {index}")))
    }

    fn column_name(&self, index: usize) -> &str {
        self.0.get(index).map_or("", |(name, _)| name)
    }
}

/// A database whose every query returns the same rows.
struct FixedRows(Vec<NamedValues>);

#[derive(Debug, PartialEq, thiserror::Error)]
enum FixedRowsError {
    #[error(transparent)]
    Query(#[from] QueryError),
    #[error(transparent)]
    Decode(#[from] DecodeError),
}

impl Session for FixedRows {
    type Error = FixedRowsError;

    async fn query_raw<R: FromRow + Send>(
        &self,
        _sql: &str,
        _params: &[ParamRef<'_>],
    ) -> Result<Vec<R>, FixedRowsError> {
        let rows: Result<Vec<R>, DecodeError> = self.0.iter().map(R::from_row).collect();
        Ok(rows?)
    }

    async fn stream_raw<R: FromRow + Send + 'static>(
        &self,
        _sql: &str,
        _params: &[ParamRef<'_>],
    ) -> Result<RowStream<'_, R, FixedRowsError>, FixedRowsError> {
        let mut rows = self.0.iter();
        Ok(RowStream::new(move |_| {
            Poll::Ready(rows.next().map(|row| Ok(R::from_row(row)?)))
        }))
    }

    async fn execute_raw(
        &self,
        _sql: &str,
        _params: &[ParamRef<'_>],
    ) -> Result<u64, FixedRowsError> {
        Ok(self.0.len() as u64)
    }
}

/// The result of a query that finishes without waiting for anything.
#[expect(clippy::panic, reason = "a query that waits fails the test loudly")]
fn run<T: Debug>(
    query: impl IntoFuture<Output = Result<T, FixedRowsError>>,
) -> Result<T, FixedRowsError> {
    let future = pin!(query.into_future());
    match future.poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(result) => result,
        Poll::Pending => panic!("the query waited for the database"),
    }
}

fn john() -> User {
    User {
        id: 1,
        name: "John".to_owned(),
        email: "john@example.com".to_owned(),
    }
}

const ID: (&str, ValueRef<'static>) = ("id", ValueRef::I32(1));
const NAME: (&str, ValueRef<'static>) = ("name", ValueRef::Text("John"));
const MAIL: (&str, ValueRef<'static>) = ("mail", ValueRef::Text("john@example.com"));

#[test]
fn a_query_renders_without_a_database() {
    let query = sql!(
        "select {}, {} from {} where {} and {} = {}",
        users.id,
        users.name,
        users,
        in_array(users.id, [1, 2]),
        users.name,
        "John"
    );

    let (sql, params) = query.to_sql();

    assert_eq!(
        sql,
        r#"select "users"."id", "users"."name" from "users" where "users"."id" in ($1, $2) and "users"."name" = $3"#
    );
    assert_eq!(
        params,
        [Value::I32(1), Value::I32(2), Value::Text("John".to_owned())]
    );
}

#[test]
fn a_struct_reads_its_columns_by_name() {
    let query = || sql!("select * from {}", users);

    // `name` and `mail` are both text, so only their names tell them apart.
    for columns in [
        vec![ID, NAME, MAIL],
        vec![MAIL, NAME, ID],
        vec![("age", ValueRef::I32(30)), ID, MAIL, NAME],
    ] {
        let db = FixedRows(vec![NamedValues(columns)]);
        assert_eq!(run(db.execute(query()).rows::<User>()), Ok(vec![john()]));
    }
}

#[test]
fn a_stream_reads_a_struct_by_name_too() {
    let db = FixedRows(vec![NamedValues(vec![MAIL, NAME, ID])]);

    let query = db.execute(sql!("select * from {}", users)).rows::<User>();
    let mut rows = run(query.stream()).unwrap();

    assert_eq!(run(rows.try_next()), Ok(Some(john())));
    assert_eq!(run(rows.try_next()), Ok(None));
}

#[test]
fn a_struct_does_not_read_a_column_of_another_name() {
    let db = FixedRows(vec![NamedValues(vec![
        ID,
        NAME,
        ("phone", ValueRef::Text("555")),
    ])]);

    let error = run(db.execute(sql!("select * from {}", users)).rows::<User>()).unwrap_err();

    assert_eq!(
        error.to_string(),
        "cannot decode column `mail`: the query returned no column of this name"
    );
}

// As after `select * from cities join users on ..`, where both have an `id`.
#[test]
fn a_struct_does_not_choose_between_two_columns_of_the_same_name() {
    let city_id = ("id", ValueRef::I32(7));
    let db = FixedRows(vec![NamedValues(vec![city_id, ID, NAME, MAIL])]);

    let error = run(db.execute(sql!("select * from {}", users)).rows::<User>()).unwrap_err();

    assert_eq!(
        error.to_string(),
        "cannot decode column `id`: the query returned several columns of this name"
    );
}

#[test]
fn a_tuple_reads_its_columns_by_position() {
    let db = FixedRows(vec![NamedValues(vec![ID, MAIL])]);

    let rows = run(db.execute(sql!("select id, mail from users")).rows());

    let expected: Vec<(i32, String)> = vec![(1, "john@example.com".to_owned())];
    assert_eq!(rows, Ok(expected));
}

fn ids(db: &FixedRows) -> ExecuteRows<(i32,), &FixedRows> {
    db.execute(sql!("select id from users")).rows()
}

#[test]
fn one_and_optional_check_the_number_of_rows() {
    let row = NamedValues(vec![ID]);
    let no_row = FixedRows(vec![]);
    let one_row = FixedRows(vec![row.clone()]);
    let two_rows = FixedRows(vec![row.clone(), row]);
    let too_many = || FixedRowsError::from(QueryError::TooManyRows { count: 2 });

    assert_eq!(run(ids(&one_row).one()), Ok((1,)));
    assert_eq!(run(ids(&one_row).optional()), Ok(Some((1,))));
    assert_eq!(run(ids(&no_row).one()), Err(QueryError::NoRow.into()));
    assert_eq!(run(ids(&no_row).optional()), Ok(None));
    assert_eq!(run(ids(&two_rows).one()), Err(too_many()));
    assert_eq!(run(ids(&two_rows).optional()), Err(too_many()));
}

// A write is refused, see `empty_condition.rs`.
#[test]
fn a_read_with_an_unfiltered_subquery_runs() {
    let db = FixedRows(vec![]);
    let every_id = select((users.id,)).from(users).where_(and([]));
    let read = sql!(
        "select * from {} where {}",
        users,
        in_array(users.id, every_id)
    );

    assert_eq!(run(db.execute(read)), Ok(0));
}
