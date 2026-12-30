//! Postgres enum columns, read and written as a Rust enum through its label
//! (decision #72), and as `String`. Setup and isolation are described in
//! `common/mod.rs`. The enum types live in `pg_temp`, so they vanish with
//! the connection like the temporary tables.

mod common;

use common::{connect, decode_error, postgres_error};
use mizzle::prelude::*;
use mizzle::{FromValueError, Value};

/// Drizzle's `pgEnum('scope', ['global', 'user'])` (`common-pt1.ts:2706`).
#[derive(Debug, Clone, Copy, PartialEq, IntoValue, FromValue)]
enum Scope {
    Global,
    User,
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "feature_flag_setting")]
struct FeatureFlagSetting {
    #[column(primary_key)]
    id: i32,
    scope: Scope,
    fallback_scope: Option<Scope>,
    allowed_scopes: Vec<Scope>,
}

const CREATE_SETTINGS: &str = "create type pg_temp.scope as enum ('global', 'user', 'team');
create temporary table feature_flag_setting (
    id integer primary key,
    scope pg_temp.scope not null,
    fallback_scope pg_temp.scope,
    allowed_scopes pg_temp.scope[] not null
);";

fn global_setting() -> FeatureFlagSetting {
    FeatureFlagSetting {
        id: 1,
        scope: Scope::Global,
        fallback_scope: None,
        allowed_scopes: Vec::new(),
    }
}

fn user_setting() -> FeatureFlagSetting {
    FeatureFlagSetting {
        id: 2,
        scope: Scope::User,
        fallback_scope: Some(Scope::Global),
        allowed_scopes: vec![Scope::User, Scope::Global],
    }
}

#[tokio::test]
async fn enum_values_round_trip() {
    let db = connect(CREATE_SETTINGS).await;

    db.insert(feature_flag_setting)
        .values(&[global_setting(), user_setting()])
        .await
        .unwrap();
    let rows = db
        .select(())
        .from(feature_flag_setting)
        .order_by(feature_flag_setting.id)
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [global_setting(), user_setting()]);
}

#[tokio::test]
async fn postgres_stores_the_labels() {
    let db = connect(CREATE_SETTINGS).await;
    db.insert(feature_flag_setting)
        .values(&user_setting())
        .await
        .unwrap();

    let text: Vec<(String, String)> = db
        .query_raw(
            "select scope::text, allowed_scopes::text from feature_flag_setting",
            &[],
        )
        .await
        .unwrap();

    assert_eq!(text, [("user".to_owned(), "{user,global}".to_owned())]);
}

#[tokio::test]
async fn an_enum_column_compares_with_a_value() {
    let db = connect(CREATE_SETTINGS).await;
    db.insert(feature_flag_setting)
        .values(&[global_setting(), user_setting()])
        .await
        .unwrap();

    let rows = db
        .select(())
        .from(feature_flag_setting)
        .where_(eq(feature_flag_setting.scope, Scope::User))
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [user_setting()]);
}

#[tokio::test]
async fn an_enum_column_reads_as_a_string() {
    // Drizzle's enum columns are strings (`pg-core/columns/enum.ts`).
    let db = connect(CREATE_SETTINGS).await;
    db.insert(feature_flag_setting)
        .values(&user_setting())
        .await
        .unwrap();

    let rows: Vec<(String, Option<String>, Vec<String>)> = db
        .query_raw(
            "select scope, fallback_scope, allowed_scopes from feature_flag_setting",
            &[],
        )
        .await
        .unwrap();

    assert_eq!(
        rows,
        [(
            "user".to_owned(),
            Some("global".to_owned()),
            vec!["user".to_owned(), "global".to_owned()]
        )]
    );
}

#[tokio::test]
async fn enums_postgres_builds_read_back() {
    let db = connect(CREATE_SETTINGS).await;

    let rows: Vec<(Scope, Vec<Scope>)> = db
        .query_raw(
            "select 'user'::pg_temp.scope, array['global', 'user']::pg_temp.scope[]",
            &[],
        )
        .await
        .unwrap();

    assert_eq!(rows, [(Scope::User, vec![Scope::Global, Scope::User])]);
}

#[tokio::test]
async fn a_label_the_rust_enum_lacks_is_a_decode_error() {
    let db = connect(CREATE_SETTINGS).await;

    let error = db
        .query_raw::<(Scope,)>("select 'team'::pg_temp.scope", &[])
        .await
        .unwrap_err();

    let error = decode_error(error);
    assert_eq!(
        error.reason(),
        &FromValueError::Invalid("`Scope` has no label `team`".to_owned())
    );
}

#[tokio::test]
async fn a_label_the_postgres_enum_lacks_is_a_postgres_error() {
    let db = connect(CREATE_SETTINGS).await;

    let error = db
        .query_raw::<(Scope,)>(
            "select $1::pg_temp.scope",
            &[(&Value::Text("admin".to_owned())).into()],
        )
        .await
        .unwrap_err();

    let error = postgres_error(error);
    let message = error.as_db_error().map(|error| error.message().to_owned());
    assert_eq!(
        message.as_deref(),
        Some("invalid input value for enum scope: \"admin\"")
    );
}

#[tokio::test]
async fn an_enum_parameter_for_an_integer_column_is_a_postgres_error() {
    let db = connect("create temporary table counters (value integer not null);").await;

    let error = db
        .query_raw::<(i32,)>(
            "select value from counters where value = $1",
            &[(&Scope::User.into_value()).into()],
        )
        .await
        .unwrap_err();

    let error = postgres_error(error);
    assert!(
        error.to_string().contains("error serializing parameter 0"),
        "{error}"
    );
}

#[tokio::test]
async fn a_renamed_label_is_the_one_postgres_stores() {
    #[derive(Debug, Clone, Copy, PartialEq, IntoValue, FromValue)]
    enum TicketStatus {
        InReview,
        #[mizzle(label = "wont-fix")]
        Rejected,
    }

    #[derive(Debug, PartialEq, Table)]
    #[table(name = "tickets")]
    struct Ticket {
        id: i32,
        status: TicketStatus,
    }

    let db = connect(
        "create type pg_temp.ticket_status as enum ('in_review', 'wont-fix');
         create temporary table tickets (id integer, status pg_temp.ticket_status not null);",
    )
    .await;
    let stored = [
        Ticket {
            id: 1,
            status: TicketStatus::InReview,
        },
        Ticket {
            id: 2,
            status: TicketStatus::Rejected,
        },
    ];
    db.insert(tickets).values(&stored).await.unwrap();

    let labels: Vec<(String,)> = db
        .query_raw("select status::text from tickets order by id", &[])
        .await
        .unwrap();
    assert_eq!(
        labels,
        [("in_review".to_owned(),), ("wont-fix".to_owned(),)]
    );

    let rows = db
        .select(())
        .from(tickets)
        .order_by(tickets.id)
        .all()
        .await
        .unwrap();
    assert_eq!(rows, stored);
}
