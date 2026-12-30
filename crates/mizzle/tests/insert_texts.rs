//! What an insert of the table's struct hands to the driver for its texts. They
//! are borrowed from one buffer of the insert, without a `Value` for each.

use std::pin::pin;
use std::sync::Mutex;
use std::task::{Context, Poll, Waker};

use mizzle::prelude::*;
use mizzle::{Cell, FromRow, InsertCells, ParamRef, QueryError, RowStream};

#[derive(Debug, Clone, IntoValue, FromValue)]
struct Email(String);

#[derive(Debug, Clone, Copy, IntoValue, FromValue)]
enum Role {
    TeamLead,
}

/// Not derived: only its `into_value` says what it is stored as.
#[derive(Debug, Clone)]
struct UpperCase(String);

impl IntoValue for UpperCase {
    fn into_value(self) -> Value {
        Value::Text(self.0.to_uppercase())
    }
}

impl FromValue for UpperCase {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        String::from_value(value).map(Self)
    }
}

#[derive(Debug, Table)]
#[table(name = "members")]
struct Member {
    #[column(generated_always_as_identity)]
    id: i32,
    name: String,
    email: Email,
    role: Role,
    code: UpperCase,
    note: Option<String>,
}

fn member(name: &str, note: Option<&str>) -> Member {
    Member {
        id: 0,
        name: name.to_owned(),
        email: Email("jane@example.com".to_owned()),
        role: Role::TeamLead,
        code: UpperCase("ab".to_owned()),
        note: note.map(str::to_owned),
    }
}

/// The rows that the CTE of an insert returns.
struct Added;

impl Alias for Added {
    const NAME: &'static str = "added";
}

/// Keeps what each insert sends: whether a parameter is a borrowed text, and its
/// value.
#[derive(Default)]
struct RecordingDatabase {
    params: Mutex<Vec<(bool, Value)>>,
}

#[expect(clippy::unwrap_used, reason = "no test panics while it holds the lock")]
impl Session for RecordingDatabase {
    type Error = QueryError;

    async fn query_raw<R: FromRow + Send>(
        &self,
        sql: &str,
        _params: &[ParamRef<'_>],
    ) -> Result<Vec<R>, QueryError> {
        unreachable!("the database got `{sql}`")
    }

    async fn stream_raw<R: FromRow + Send + 'static>(
        &self,
        sql: &str,
        _params: &[ParamRef<'_>],
    ) -> Result<RowStream<'_, R, QueryError>, QueryError> {
        unreachable!("the database got `{sql}`")
    }

    async fn execute_raw(&self, _sql: &str, params: &[ParamRef<'_>]) -> Result<u64, QueryError> {
        let params = params
            .iter()
            .map(|param| (matches!(param, ParamRef::Text(_)), param.to_value()));
        self.params.lock().unwrap().extend(params);
        Ok(1)
    }
}

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

#[test]
fn the_texts_of_a_struct_are_borrowed_from_the_insert() {
    let db = RecordingDatabase::default();
    let jane = member("Jane", Some("gift"));

    {
        let insert = pin!(db.insert(members).values(&jane).into_future());
        let result = insert.poll(&mut Context::from_waker(Waker::noop()));
        assert!(matches!(result, Poll::Ready(Ok(1))));
    }

    let sent = db.params.into_inner().unwrap();
    assert_eq!(
        sent,
        [
            (true, text("Jane")),
            (true, text("jane@example.com")),
            (true, text("team_lead")),
            (false, text("AB")),
            (true, text("gift")),
        ]
    );
}

#[test]
fn each_text_keeps_its_own_part_of_the_buffer() {
    let rows = [
        member("", None),
        member("Zoë", Some("")),
        member("李", Some("ü")),
    ];

    let (_, params) = insert(members).values(&rows).to_sql();

    let names_and_notes: Vec<&Value> = params
        .chunks(5)
        .flat_map(|row| [&row[0], &row[4]])
        .collect();
    assert_eq!(
        names_and_notes,
        [
            &text(""),
            &Value::Null,
            &text("Zoë"),
            &text(""),
            &text("李"),
            &text("ü"),
        ]
    );
}

#[test]
fn a_text_is_written_as_a_literal_where_values_are_inlined() {
    let added = members.cte_alias::<Added>();
    let inserted = insert(members)
        .values(&member("O'Hara", None))
        .returning()
        .as_cte(added);
    let ids = with([inserted]).select((added.id,)).from(cte(added));

    let is_added = in_array(members.id, ids).inline_params();
    let (sql, params) = select((members.id,))
        .from(members)
        .where_(is_added)
        .to_sql();

    assert!(sql.contains("values ('O''Hara', "), "{sql}");
    assert_eq!(params, []);
}

#[test]
fn a_borrowed_text_equals_the_same_text_in_a_value() {
    let john = text("John");
    assert_eq!(ParamRef::from("John"), ParamRef::from(&john));
    assert_eq!(ParamRef::from(&john), ParamRef::from("John"));
    assert_ne!(ParamRef::from("Jane"), ParamRef::from(&john));
    assert_ne!(ParamRef::from(""), ParamRef::from(&Value::Null));

    let mut borrowed = InsertCells::default();
    borrowed.push_text("John");
    let mut owned = InsertCells::default();
    owned.push(Cell::Value(john));
    assert_eq!(borrowed, owned);
    assert_eq!(owned, borrowed);

    // The same texts together, but not the same cells.
    let (mut left, mut right) = (InsertCells::default(), InsertCells::default());
    left.push_text("a");
    left.push_text("bc");
    right.push_text("ab");
    right.push_text("c");
    assert_ne!(left, right);

    owned.push(Cell::Default);
    assert_ne!(borrowed, owned);
}
