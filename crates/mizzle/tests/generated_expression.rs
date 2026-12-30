//! The expression of a generated column, `#[column(generated = ..)]`, as a migration writes
//! it. The kit's `tests/pg_generated.rs` runs such migrations on Postgres.

use mizzle::ColumnInfo;
use mizzle::prelude::*;

fn expressions<T: Table>(_table: T) -> Vec<Option<String>> {
    T::COLUMNS.iter().map(ColumnInfo::generated_sql).collect()
}

fn some(sql: &str) -> Option<String> {
    Some(sql.to_owned())
}

#[test]
fn an_expression_names_its_columns_with_their_table() {
    #[derive(Table)]
    #[table(schema = "shop", name = "lines")]
    struct Line {
        price: i32,
        #[column(name = "amount")]
        quantity: i32,
        #[column(generated = sql!("{} * {}", lines.price, lines.quantity))]
        total: i32,
    }

    assert_eq!(
        expressions(lines),
        [
            None,
            None,
            some(r#""shop"."lines"."price" * "shop"."lines"."amount""#)
        ]
    );
}

#[test]
fn a_value_is_a_literal() {
    #[derive(Clone, IntoValue, FromValue)]
    enum Role {
        Admin,
    }
    #[derive(Table)]
    #[table(name = "users")]
    struct User {
        name: Option<String>,
        #[column(generated = sql!("coalesce({}, {})", users.name, "it's empty"))]
        label: String,
        #[column(generated = Role::Admin)]
        role: Role,
        #[column(generated = Some(10))]
        level: Option<i32>,
    }

    assert_eq!(
        expressions(users),
        [
            None,
            some(r#"coalesce("users"."name", 'it''s empty')"#),
            some("'admin'"),
            some("10"),
        ]
    );
}

// An expression with a type of its own, such as a condition, must fit the field.
#[test]
fn a_condition_can_be_the_expression() {
    #[derive(Table)]
    #[table(name = "users")]
    struct User {
        name: Option<String>,
        #[column(generated = is_null(users.name))]
        is_anonymous: bool,
    }

    assert_eq!(
        expressions(users),
        [None, some(r#"("users"."name" is null)"#)]
    );
}
