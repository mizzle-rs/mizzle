//! The `tracing` feature: the span of each query and what its fields say.

#![cfg(feature = "tracing")]
#![expect(clippy::expect_used, reason = "test setup fails the test loudly")]

mod common;

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{connect, pool_builder, test_config};
use mizzle::prelude::*;
use mizzle_postgres::deadpool_postgres::Runtime;
use mizzle_postgres::{Database, Error, TransactionOptions};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::subscriber::DefaultGuard;
use tracing_subscriber::Layer;
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::registry::LookupSpan;

#[derive(Debug, Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
}

const CREATE_USERS: &str = "
    create temporary table users (id integer primary key, name text not null);
    insert into users values (1, 'John'), (2, 'Jane');
";

/// A span that has ended.
#[derive(Debug, Clone)]
struct EndedSpan {
    name: &'static str,
    parent: Option<&'static str>,
    fields: Fields,
}

impl EndedSpan {
    /// The value of a field, as text, or `None` when the query left it empty.
    fn field(&self, name: &str) -> Option<&str> {
        self.fields.0.get(name).map(String::as_str)
    }

    fn sql(&self) -> &str {
        self.field("db.query.text").expect("a query span has SQL")
    }
}

#[derive(Debug, Clone, Default)]
struct Fields(BTreeMap<&'static str, String>);

impl Visit for Fields {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.0.insert(field.name(), value.to_owned());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        self.0.insert(field.name(), format!("{value:?}"));
    }
}

/// Collects the spans of this crate's queries in the order in which they end.
#[derive(Debug, Clone, Default)]
struct QuerySpans(Arc<Mutex<Vec<EndedSpan>>>);

impl QuerySpans {
    /// Collects the spans of this thread until the guard is dropped.
    fn collect() -> (Self, DefaultGuard) {
        let spans = Self::default();
        let subscriber = tracing_subscriber::registry().with(spans.clone());
        (spans, tracing::subscriber::set_default(subscriber))
    }

    /// The spans that ended since the last call.
    fn take(&self) -> Vec<EndedSpan> {
        std::mem::take(&mut self.0.lock().expect("no test panicked with the lock"))
    }

    /// The only span that ended since the last call.
    #[track_caller]
    fn take_one(&self) -> EndedSpan {
        let mut spans = self.take();
        assert_eq!(spans.len(), 1, "{spans:?}");
        spans.remove(0)
    }
}

impl<S> Layer<S> for QuerySpans
where
    S: tracing::Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(&self, attributes: &Attributes<'_>, id: &Id, context: Context<'_, S>) {
        let mut fields = Fields::default();
        attributes.record(&mut fields);
        let span = context.span(id).expect("the span is new");
        span.extensions_mut().insert(fields);
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, context: Context<'_, S>) {
        let span = context.span(id).expect("the span is open");
        if let Some(fields) = span.extensions_mut().get_mut::<Fields>() {
            values.record(fields);
        }
    }

    fn on_close(&self, id: Id, context: Context<'_, S>) {
        let span = context.span(&id).expect("the span is closing");
        if span.metadata().target() != "mizzle_postgres" {
            return;
        }
        let fields = span.extensions_mut().remove().unwrap_or_default();
        let ended = EndedSpan {
            name: span.name(),
            parent: span.parent().map(|parent| parent.name()),
            fields,
        };
        self.0.lock().expect("no test panicked").push(ended);
    }
}

#[tokio::test]
async fn a_select_is_a_span_with_its_sql_and_row_count() {
    let db = connect(CREATE_USERS).await;
    let (spans, _guard) = QuerySpans::collect();

    let query = db.select(()).from(users).where_(gt(users.id, 0));
    query.all().await.unwrap();

    let span = spans.take_one();
    assert_eq!(span.name, "postgresql");
    let expected = [
        (
            "db.query.text",
            r#"select "id", "name" from "users" where "users"."id" > $1"#,
        ),
        ("db.response.returned_rows", "2"),
        ("db.system.name", "postgresql"),
        ("otel.kind", "client"),
    ];
    let fields: Vec<_> = span
        .fields
        .0
        .iter()
        .map(|(k, v)| (*k, v.as_str()))
        .collect();
    assert_eq!(fields, expected);
}

#[tokio::test]
async fn a_write_records_the_rows_it_affected() {
    let db = connect(CREATE_USERS).await;
    let (spans, _guard) = QuerySpans::collect();

    db.update(users).set(users.name, "Joe").await.unwrap();
    let update = spans.take_one();
    db.delete(users).returning().await.unwrap();
    let delete_returning = spans.take_one();

    assert_eq!(update.field("rows_affected"), Some("2"));
    assert_eq!(update.field("db.response.returned_rows"), None);
    assert_eq!(
        delete_returning.field("db.response.returned_rows"),
        Some("2")
    );
    assert_eq!(delete_returning.field("rows_affected"), None);
}

#[tokio::test]
async fn a_query_that_postgres_refuses_records_the_code() {
    let db = connect(CREATE_USERS).await;
    let (spans, _guard) = QuerySpans::collect();

    let john = User {
        id: 1,
        name: "Secret".to_owned(),
    };
    db.insert(users).values(&john).await.unwrap_err();

    let span = spans.take_one();
    assert_eq!(span.field("db.response.status_code"), Some("23505"));
    assert_eq!(span.field("error.type"), Some("23505"));
    assert_eq!(span.field("otel.status_code"), Some("error"));
    assert_eq!(span.field("rows_affected"), None);
}

/// Postgres quotes an unknown enum label in its message, so the message of an
/// error must stay out of the span too.
#[tokio::test]
async fn no_field_contains_the_value_of_a_parameter() {
    let db = connect("create type pg_temp.mood as enum ('happy')").await;
    let (spans, _guard) = QuerySpans::collect();

    let query = sql!("select {}::pg_temp.mood", "secret");
    let error = db.execute(query).await.unwrap_err();
    assert!(error.to_string().contains("secret"), "{error}");

    let span = spans.take_one();
    assert_eq!(span.field("error.type"), Some("22P02"));
    let fields = format!("{:?}", span.fields);
    assert!(!fields.contains("secret"), "{fields}");
}

#[tokio::test]
async fn a_row_that_does_not_decode_is_a_decode_error() {
    let db = connect(CREATE_USERS).await;
    let (spans, _guard) = QuerySpans::collect();

    let query = sql!("select 'not a number'");
    let result: Result<Vec<(i32,)>, Error> = db.execute(query).rows().await;
    result.unwrap_err();

    let span = spans.take_one();
    assert_eq!(span.field("error.type"), Some("decode"));
    assert_eq!(span.field("db.response.status_code"), None);
}

#[tokio::test]
async fn waiting_too_long_for_a_connection_is_in_the_span() {
    let pool = pool_builder(test_config())
        .max_size(1)
        .wait_timeout(Some(Duration::from_millis(50)))
        .runtime(Runtime::Tokio1)
        .build()
        .unwrap();
    let db = Database::new(pool.clone());
    let _only_connection = pool.get().await.unwrap();
    let (spans, _guard) = QuerySpans::collect();

    db.select(()).from(users).all().await.unwrap_err();
    let select = spans.take_one();
    db.begin().await.unwrap_err();
    let begin = spans.take_one();

    assert_eq!(select.field("error.type"), Some("pool_timeout"));
    assert_eq!(begin.field("error.type"), Some("pool_timeout"));
    assert_eq!(begin.sql(), "begin");
}

#[tokio::test]
async fn a_database_that_cannot_be_reached_is_a_pool_error() {
    // Nothing listens on port 1.
    let config = "postgres://drizzle@127.0.0.1:1/drizzle".parse().unwrap();
    let db = Database::new(pool_builder(config).build().unwrap());
    let (spans, _guard) = QuerySpans::collect();

    db.delete(users).await.unwrap_err();

    assert_eq!(spans.take_one().field("error.type"), Some("pool"));
}

/// The code of a refused login comes from Postgres, through the pool.
#[tokio::test]
async fn a_refused_connection_records_the_code() {
    let mut config = test_config();
    config.dbname("no_such_database");
    let db = Database::new(pool_builder(config).build().unwrap());
    let (spans, _guard) = QuerySpans::collect();

    db.delete(users).await.unwrap_err();

    let span = spans.take_one();
    assert_eq!(span.field("error.type"), Some("3D000"));
    assert_eq!(span.field("db.response.status_code"), Some("3D000"));
}

#[tokio::test]
async fn each_statement_of_a_transaction_is_a_span() {
    let db = connect(CREATE_USERS).await;
    let (spans, _guard) = QuerySpans::collect();

    let options = TransactionOptions::repeatable_read();
    db.transaction_with(options, async |tx| {
        tx.transaction(async |nested| nested.delete(users).where_(eq(users.id, 1)).await)
            .await?;
        tx.count(users).await
    })
    .await
    .unwrap();
    let saved = spans.take();
    db.begin().await.unwrap().rollback().await.unwrap();
    let rolled_back = spans.take();

    let sql: Vec<_> = saved.iter().map(EndedSpan::sql).collect();
    let expected = [
        "begin isolation level repeatable read",
        "savepoint sp1",
        r#"delete from "users" where "users"."id" = $1"#,
        "release savepoint sp1",
        r#"select count(*) from "users""#,
        "select 1; commit",
    ];
    assert_eq!(sql, expected);
    let sql: Vec<_> = rolled_back.iter().map(EndedSpan::sql).collect();
    assert_eq!(sql, ["begin", "rollback"]);
}

#[tokio::test]
async fn the_span_is_inside_the_span_of_the_caller() {
    use tracing::Instrument;

    let db = connect(CREATE_USERS).await;
    let (spans, _guard) = QuerySpans::collect();

    let request = tracing::info_span!("request");
    let query = async { db.count(users).await };
    query.instrument(request).await.unwrap();

    assert_eq!(spans.take_one().parent, Some("request"));
}

/// Its span has no row count and no error, as the crate docs say.
#[tokio::test]
async fn a_dropped_query_ends_its_span() {
    let db = connect("").await;
    let (spans, _guard) = QuerySpans::collect();

    let query = db.execute_raw("select pg_sleep(0.3)", &[]);
    let cancelled = tokio::time::timeout(Duration::from_millis(50), query).await;
    assert!(cancelled.is_err(), "the query is still running");

    let span = spans.take_one();
    assert_eq!(span.field("rows_affected"), None);
    assert_eq!(span.field("error.type"), None);
}

#[tokio::test]
async fn the_span_of_a_stream_ends_when_it_returns_none() {
    let db = connect(CREATE_USERS).await;
    let (spans, _guard) = QuerySpans::collect();

    let mut rows = db.select(()).from(users).stream().await.unwrap();
    rows.try_next().await.unwrap();
    rows.try_next().await.unwrap();
    assert!(spans.take().is_empty());
    assert!(rows.try_next().await.unwrap().is_none());

    // `rows` still exists.
    let span = spans.take_one();
    assert_eq!(span.sql(), r#"select "id", "name" from "users""#);
    assert_eq!(span.field("db.response.returned_rows"), Some("2"));
    drop(rows);
}

#[tokio::test]
async fn a_stream_records_an_error_of_a_later_row() {
    let db = connect("").await;
    let (spans, _guard) = QuerySpans::collect();

    let query = sql!("select 1 / (2 - i) from generate_series(1, 2) as i");
    let mut rows = db.execute(query).rows::<(i32,)>().stream().await.unwrap();
    rows.try_next().await.unwrap();
    rows.try_next().await.unwrap_err();

    let span = spans.take_one();
    assert_eq!(span.field("error.type"), Some("22012"));
    assert_eq!(span.field("db.response.returned_rows"), None);
}

#[tokio::test]
async fn a_half_read_stream_has_no_row_count() {
    let db = connect(CREATE_USERS).await;
    let (spans, _guard) = QuerySpans::collect();

    let mut rows = db.select(()).from(users).stream().await.unwrap();
    rows.try_next().await.unwrap();
    drop(rows);

    let span = spans.take_one();
    assert_eq!(span.field("db.response.returned_rows"), None);
    assert_eq!(span.field("error.type"), None);
}
