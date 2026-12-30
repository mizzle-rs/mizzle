//! Prepared queries and placeholders (decision #92): what they render, which
//! values they send, and what is refused before it reaches the database. The
//! cases of Drizzle, which need Postgres, are in the `common_pt1.rs` and
//! `common_pt2.rs` of `mizzle-postgres`.

mod unreachable_database;

use std::pin::pin;
use std::sync::Mutex;
use std::sync::atomic::{AtomicI32, Ordering};
use std::task::{Context, Poll, Waker};

use mizzle::prelude::*;
use mizzle::{FromRow, ParamRef, QueryError, RowStream};
use unreachable_database::UnreachableDatabase;

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "posts")]
struct Post {
    id: i64,
    tags: Vec<String>,
}

#[derive(Placeholders)]
struct UsersPage {
    min_id: i32,
    limit: i64,
    offset: i64,
}

#[derive(Placeholders)]
struct Rename {
    id: i32,
    name: String,
}

#[derive(Placeholders)]
struct UserIds {
    ids: Vec<i32>,
}

#[derive(Placeholders)]
struct Tags {
    tags: Vec<String>,
}

/// A database without rows that keeps every query it gets.
#[derive(Default)]
struct RecordingDatabase {
    queries: Mutex<Vec<(String, Vec<Value>)>>,
}

#[expect(clippy::unwrap_used, reason = "no test panics while it holds the lock")]
impl RecordingDatabase {
    fn record(&self, sql: &str, params: &[ParamRef<'_>]) {
        let params = params.iter().map(|param| param.to_value()).collect();
        self.queries.lock().unwrap().push((sql.to_owned(), params));
    }

    /// The parameters of each query, after checking that all had this text.
    #[track_caller]
    fn params_of(self, sql: &str) -> Vec<Vec<Value>> {
        let queries = self.queries.into_inner().unwrap();
        queries
            .into_iter()
            .map(|(text, params)| {
                assert_eq!(text, sql);
                params
            })
            .collect()
    }
}

impl Session for RecordingDatabase {
    type Error = QueryError;

    async fn query_raw<R: FromRow + Send>(
        &self,
        sql: &str,
        params: &[ParamRef<'_>],
    ) -> Result<Vec<R>, QueryError> {
        self.record(sql, params);
        Ok(Vec::new())
    }

    async fn stream_raw<R: FromRow + Send + 'static>(
        &self,
        sql: &str,
        params: &[ParamRef<'_>],
    ) -> Result<RowStream<'_, R, QueryError>, QueryError> {
        self.record(sql, params);
        Ok(RowStream::new(|_| Poll::Ready(None)))
    }

    async fn execute_raw(&self, sql: &str, params: &[ParamRef<'_>]) -> Result<u64, QueryError> {
        self.record(sql, params);
        Ok(1)
    }
}

/// The result of a query on one of the databases above, which never wait.
#[expect(clippy::panic, reason = "a query that waits fails the test loudly")]
fn finish<T>(query: impl Future<Output = T>) -> T {
    match pin!(query).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(result) => result,
        Poll::Pending => panic!("the query waited for the database"),
    }
}

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

#[test]
fn a_select_sends_the_values_of_each_run() {
    let input = UsersPage::placeholders();
    let page = select(())
        .from(users)
        .where_(and([gt(users.id, input.min_id), ne(users.name, "John")]))
        .limit(input.limit)
        .offset(input.offset)
        .prepare();

    let db = RecordingDatabase::default();
    for min_id in [7, 8] {
        let values = UsersPage {
            min_id,
            limit: 10,
            offset: 20,
        };
        assert_eq!(finish(page.execute(&db, values)), Ok(Vec::new()));
    }

    let params = |min_id| {
        vec![
            Value::I32(min_id),
            text("John"),
            Value::I64(10),
            Value::I64(20),
        ]
    };
    assert_eq!(
        db.params_of(
            r#"select "id", "name" from "users" where (("users"."id" > $1) and ("users"."name" <> $2)) limit $3 offset $4"#
        ),
        [params(7), params(8)]
    );
}

#[test]
fn one_and_optional_check_the_number_of_rows() {
    let db = RecordingDatabase::default();
    let all = db.select((users.id,)).from(users).prepare();
    assert_eq!(finish(all.one(&db, ())), Err(QueryError::NoRow));
    assert_eq!(finish(all.optional(&db, ())), Ok(None));
}

#[test]
fn a_placeholder_can_stand_in_several_places() {
    let input = Rename::placeholders();
    let query = update(users)
        .set(users.name, input.name)
        .where_(and([eq(users.id, input.id), ne(users.name, input.name)]))
        .prepare();

    let db = RecordingDatabase::default();
    let values = Rename {
        id: 1,
        name: "Jane".to_owned(),
    };
    assert_eq!(finish(query.execute(&db, values)), Ok(1));
    assert_eq!(
        db.params_of(
            r#"update "users" set "name" = $1 where (("users"."id" = $2) and ("users"."name" <> $3))"#
        ),
        [[text("Jane"), Value::I32(1), text("Jane")]]
    );
}

#[test]
fn every_kind_of_write_can_be_prepared() {
    let input = Rename::placeholders();
    let row = PartialRow::new(users)
        .set(users.id, input.id)
        .set(users.name, input.name);
    let listed = [(input.id, input.name)];
    let on_conflict = DoUpdate::target(users.id).set(users.name, input.name);
    let insert_row = insert(users).values(&row);
    let insert_listed = insert(users)
        .columns((users.id, users.name))
        .values(listed)
        .on_conflict_do_update(on_conflict);
    let change = update(users)
        .set(users.name, input.name)
        .where_(eq(users.id, input.id));
    let remove = delete(users).where_(and([eq(users.id, input.id), eq(users.name, input.name)]));

    let values = || Rename {
        id: 1,
        name: "Jane".to_owned(),
    };
    let (id, name) = (Value::I32(1), text("Jane"));

    let db = RecordingDatabase::default();
    let query = insert_row.clone().prepare();
    assert_eq!(finish(query.execute(&db, values())), Ok(1));
    assert_eq!(
        db.params_of(r#"insert into "users" ("id", "name") values ($1, $2)"#),
        [[id.clone(), name.clone()]]
    );

    let db = RecordingDatabase::default();
    let query = insert_row.returning().prepare();
    assert_eq!(finish(query.execute(&db, values())), Ok(Vec::new()));
    assert_eq!(
        db.params_of(
            r#"insert into "users" ("id", "name") values ($1, $2) returning "id", "name""#
        ),
        [[id.clone(), name.clone()]]
    );

    let db = RecordingDatabase::default();
    let query = insert_listed.prepare();
    assert_eq!(finish(query.execute(&db, values())), Ok(1));
    assert_eq!(
        db.params_of(
            r#"insert into "users" ("id", "name") values ($1, $2) on conflict ("id") do update set "name" = $3"#
        ),
        [[id.clone(), name.clone(), name.clone()]]
    );

    let db = RecordingDatabase::default();
    let query = change.returning_columns((users.id,)).prepare();
    assert_eq!(finish(query.optional(&db, values())), Ok(None));
    assert_eq!(
        db.params_of(r#"update "users" set "name" = $1 where "users"."id" = $2 returning "id""#),
        [[name.clone(), id.clone()]]
    );

    let db = RecordingDatabase::default();
    let query = remove.clone().prepare();
    assert_eq!(finish(query.execute(&db, values())), Ok(1));
    assert_eq!(
        db.params_of(
            r#"delete from "users" where (("users"."id" = $1) and ("users"."name" = $2))"#
        ),
        [[id.clone(), name.clone()]]
    );

    let db = RecordingDatabase::default();
    let query = remove.returning().prepare();
    assert_eq!(finish(query.one(&db, values())), Err(QueryError::NoRow));
    assert_eq!(
        db.params_of(
            r#"delete from "users" where (("users"."id" = $1) and ("users"."name" = $2)) returning "id", "name""#
        ),
        [[id, name]]
    );
}

#[test]
fn a_count_and_a_whole_query_in_sql_can_be_prepared() {
    let input = Rename::placeholders();
    let values = || Rename {
        id: 1,
        name: "Jane".to_owned(),
    };

    let db = RecordingDatabase::default();
    let count = db.count(users).where_(eq(users.id, input.id)).prepare();
    assert_eq!(finish(count.execute(&db, values())), Err(QueryError::NoRow));
    assert_eq!(
        db.params_of(r#"select count(*) from "users" where "users"."id" = $1"#),
        [[Value::I32(1)]]
    );

    let db = RecordingDatabase::default();
    let rename = sql!(
        "update {} set name = {} where id = {}",
        users,
        input.name,
        input.id
    );
    let query = db.execute(rename.clone()).prepare();
    assert_eq!(finish(query.execute(&db, values())), Ok(1));
    let query = db.execute(rename).rows::<User>().prepare();
    assert_eq!(finish(query.execute(&db, values())), Ok(Vec::new()));
    assert_eq!(
        db.params_of(r#"update "users" set name = $1 where id = $2"#),
        [[text("Jane"), Value::I32(1)], [text("Jane"), Value::I32(1)]]
    );
}

#[test]
fn in_array_of_a_placeholder_is_one_array_parameter() {
    let input = UserIds::placeholders();
    let listed = select(())
        .from(users)
        .where_(in_array(users.id, input.ids))
        .prepare();
    let others = select(())
        .from(users)
        .where_(not_in_array(users.id, input.ids))
        .prepare();

    let db = RecordingDatabase::default();
    let ids = vec![1, 2];
    finish(listed.execute(&db, UserIds { ids })).unwrap();
    finish(listed.execute(&db, UserIds { ids: Vec::new() })).unwrap();
    assert_eq!(
        db.params_of(r#"select "id", "name" from "users" where "users"."id" = any($1)"#),
        [
            [Value::Array(vec![Value::I32(1), Value::I32(2)])],
            [Value::Array(Vec::new())]
        ]
    );

    let db = RecordingDatabase::default();
    finish(others.execute(&db, UserIds { ids: vec![3] })).unwrap();
    assert_eq!(
        db.params_of(r#"select "id", "name" from "users" where "users"."id" <> all($1)"#),
        [[Value::Array(vec![Value::I32(3)])]]
    );
}

#[test]
fn in_array_of_single_placeholders_keeps_one_parameter_for_each() {
    let input = UsersPage::placeholders();
    let (sql, _) = select(())
        .from(posts)
        .where_(in_array(posts.id, [input.limit, input.offset]))
        .to_sql();
    assert_eq!(
        sql,
        r#"select "id", "tags" from "posts" where "posts"."id" in ($1, $2)"#
    );
}

#[test]
fn an_array_operator_refuses_an_empty_list_in_a_placeholder() {
    let input = Tags::placeholders();
    let remove = delete(posts)
        .where_(array_contains(posts.tags, input.tags))
        .prepare();

    let nothing = Tags { tags: Vec::new() };
    assert_eq!(
        finish(remove.execute(&UnreachableDatabase, nothing)),
        Err(QueryError::EmptyArray)
    );

    let db = RecordingDatabase::default();
    let tags = vec!["rust".to_owned()];
    assert_eq!(finish(remove.execute(&db, Tags { tags })), Ok(1));
    assert_eq!(
        db.params_of(r#"delete from "posts" where "posts"."tags" @> $1"#),
        [[Value::Array(vec![text("rust")])]]
    );
}

#[test]
fn an_empty_list_can_be_written_or_compared() {
    let input = Tags::placeholders();
    let clear = update(posts)
        .set(posts.tags, input.tags)
        .where_(ne(posts.tags, input.tags))
        .prepare();

    let db = RecordingDatabase::default();
    let nothing = Tags { tags: Vec::new() };
    assert_eq!(finish(clear.execute(&db, nothing)), Ok(1));
    let empty = Value::Array(Vec::new());
    assert_eq!(
        db.params_of(r#"update "posts" set "tags" = $1 where "posts"."tags" <> $2"#),
        [[empty.clone(), empty]]
    );
}

#[test]
fn inline_params_leaves_a_placeholder_as_a_parameter() {
    let input = Rename::placeholders();
    let condition = sql!("{} = {} or {} = {}", users.id, 5, users.id, input.id);
    let query = select(())
        .from(users)
        .where_(condition.inline_params())
        .prepare();

    let db = RecordingDatabase::default();
    let values = Rename {
        id: 1,
        name: String::new(),
    };
    finish(query.execute(&db, values)).unwrap();
    assert_eq!(
        db.params_of(
            r#"select "id", "name" from "users" where "users"."id" = 5 or "users"."id" = $1"#
        ),
        [[Value::I32(1)]]
    );
}

#[test]
fn a_placeholder_in_an_inlined_subquery_stays_a_parameter() {
    let input = Rename::placeholders();
    let ids = select((users.id,))
        .from(users)
        .where_(and([gt(users.id, 5), ne(users.id, input.id)]));
    let (sql, params) = select(())
        .from(users)
        .where_(in_array(users.id, ids).inline_params())
        .to_sql();
    assert_eq!(
        sql,
        r#"select "id", "name" from "users" where "users"."id" in (select "users"."id" from "users" where (("users"."id" > 5) and ("users"."id" <> $1)))"#
    );
    assert!(matches!(params[..], [Value::Placeholder(_)]));
}

#[test]
fn a_query_with_a_placeholder_does_not_run_without_prepare() {
    let db = UnreachableDatabase;
    let input = Rename::placeholders();
    let missing = |name| QueryError::MissingPlaceholderValue { name };

    let query = db.select(()).from(users).where_(eq(users.id, input.id));
    assert_eq!(finish(query.all()), Err(missing("id")));

    let query = db.update(users).set(users.name, input.name);
    assert_eq!(finish(query.into_future()), Err(missing("name")));

    let row = PartialRow::new(users).set(users.name, input.name);
    let query = db.insert(users).values(&row);
    assert_eq!(finish(query.into_future()), Err(missing("name")));

    let query = db.delete(users).where_(eq(users.id, input.id));
    assert_eq!(finish(query.into_future()), Err(missing("id")));

    let query = db.execute(sql!("select {}", input.id));
    assert_eq!(finish(query.into_future()), Err(missing("id")));

    assert_eq!(
        missing("id").to_string(),
        "no value for the placeholder `id`: call `prepare` and run the query with the struct that has this field"
    );
}

#[test]
fn a_placeholder_of_another_struct_is_refused() {
    let query = delete(users)
        .where_(eq(users.id, Rename::placeholders().id))
        .prepare();
    let values = UserIds { ids: vec![1] };
    assert_eq!(
        finish(query.execute(&UnreachableDatabase, values)),
        Err(QueryError::MissingPlaceholderValue { name: "id" })
    );
}

#[test]
fn a_stream_is_refused_before_it_runs() {
    let db = UnreachableDatabase;
    let by_id = select(())
        .from(users)
        .where_(eq(users.id, Rename::placeholders().id))
        .prepare();
    let values = UserIds { ids: vec![1] };
    let refused = finish(by_id.stream(&db, values)).err();
    assert_eq!(
        refused,
        Some(QueryError::MissingPlaceholderValue { name: "id" })
    );

    let unfiltered = select((users.id,)).from(users).where_(and([]));
    let of_no_filter = in_array(users.id, unfiltered);
    let query = sql!("delete from {} where {} returning id", users, of_no_filter);
    let remove = db.execute(query).rows::<(i32,)>();
    assert_eq!(
        finish(remove.clone().stream()).err(),
        Some(QueryError::EmptyCondition)
    );
    let refused = finish(remove.prepare::<()>().stream(&db, ())).err();
    assert_eq!(refused, Some(QueryError::EmptyCondition));
}

#[test]
fn a_prepared_write_with_an_empty_condition_is_refused() {
    let query = delete(users).where_(and([])).prepare();
    assert_eq!(
        finish(query.execute(&UnreachableDatabase, ())),
        Err(QueryError::EmptyCondition)
    );
}

#[test]
fn a_prepared_insert_without_rows_does_nothing() {
    let nobody: [User; 0] = [];
    let query = insert(users).values(&nobody);
    let returning = query.clone().returning().prepare();
    let query = query.prepare();
    assert_eq!(finish(query.execute(&UnreachableDatabase, ())), Ok(0));
    assert_eq!(
        finish(returning.execute(&UnreachableDatabase, ())),
        Ok(Vec::new())
    );
}

/// As in Drizzle: the function runs when the query is prepared, not in each run.
/// The docs of `Prepared` say what to do instead.
#[test]
fn a_column_function_is_called_once_by_prepare() {
    static CALLS: AtomicI32 = AtomicI32::new(0);

    fn next_version() -> i32 {
        CALLS.fetch_add(1, Ordering::Relaxed) + 1
    }

    #[derive(Table)]
    #[table(name = "notes")]
    struct Note {
        id: i32,
        #[column(on_update_fn = next_version)]
        version: i32,
    }

    let change = update(notes).set(notes.id, 7).prepare();
    let db = RecordingDatabase::default();
    for _ in 0..2 {
        assert_eq!(finish(change.execute(&db, ())), Ok(1));
    }
    let same = [Value::I32(7), Value::I32(1)];
    assert_eq!(
        db.params_of(r#"update "notes" set "id" = $1, "version" = $2"#),
        [same.clone(), same]
    );
}

/// A prepared query can live in a `static` or a struct field, so its type can be
/// written, and its future can run in `tokio::spawn`.
#[test]
fn a_prepared_query_has_a_type_to_write_and_a_send_future() {
    struct Queries {
        rename: Prepared<Rename, Update<UserTable>>,
        find: Prepared<UserIds, Select<UserTable>>,
    }

    fn assert_send(_: impl Send) {}

    let input = UserIds::placeholders();
    let rename = Rename::placeholders();
    let queries = Queries {
        rename: update(users).set(users.name, rename.name).prepare(),
        find: select(())
            .from(users)
            .where_(in_array(users.id, input.ids))
            .prepare(),
    };
    let db = UnreachableDatabase;
    let name = "Jane".to_owned();
    assert_send(queries.rename.execute(&db, Rename { id: 1, name }));
    assert_send(queries.find.optional(&db, UserIds { ids: Vec::new() }));
}
