//! Values whose type the compiler infers from the column. An impl of `Operand`
//! or `ColumnValue` for `Option<&str>` or `&String` makes them ambiguous, and
//! this file then fails to compile with "type annotations needed" (#181).

use mizzle::prelude::*;

#[derive(Debug, Clone, Table)]
#[table(name = "users")]
struct User {
    name: String,
    nick: Option<String>,
}

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

fn parameters(condition: Condition<UserTable>) -> Vec<Value> {
    select(()).from(users).where_(condition).to_sql().1
}

#[test]
fn a_condition_infers_the_type_of_a_text() {
    let name = "John".to_owned();

    assert_eq!(parameters(eq(users.name, name.as_ref())), [text("John")]);
    assert_eq!(parameters(eq(users.nick, Some("Jo".into()))), [text("Jo")]);
    assert_eq!(parameters(eq(users.nick, None)), [Value::Null]);
}

#[test]
fn set_infers_the_type_of_a_text() {
    let name = "John".to_owned();

    let (_, params) = update(users)
        .set(users.name, name.as_ref())
        .set(users.nick, Some("Jo".into()))
        .to_sql();
    assert_eq!(params, [text("John"), text("Jo")]);

    let (_, params) = update(users).set(users.nick, None).to_sql();
    assert_eq!(params, [Value::Null]);
}

#[test]
fn borrowed_texts_have_a_short_form() {
    let nick: Option<&str> = Some("Jo");
    let names = ["John".to_owned(), "Jane".to_owned()];

    assert_eq!(
        parameters(eq(users.nick, nick.map(str::to_owned))),
        [text("Jo")]
    );
    assert_eq!(
        parameters(in_array(users.name, names.iter().map(String::as_str))),
        [text("John"), text("Jane")]
    );
}
