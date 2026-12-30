//! The snapshot of a schema, in drizzle-kit's format 8.

mod common;

use common::{ORIGIN, entries, error_of, field_of_entries, snapshot_file};
use mizzle::prelude::*;
use mizzle::{Schema, define};
use mizzle_kit::Snapshot;
use serde_json::json;

// The file that drizzle-kit wrote for the same table:
// drizzle-kit/tests/postgres/old-snapshots/format-8-linear/20260928145207_init/snapshot.json
#[test]
fn a_snapshot_is_the_file_that_drizzle_kit_writes() {
    #[derive(Table)]
    #[table(name = "users")]
    struct User {
        #[column(primary_key)]
        id: i32,
        #[column(sql_type = "varchar")]
        email: Option<String>,
    }

    let expected = json!({
        "version": "8",
        "dialect": "postgres",
        "id": "an-id",
        "prevIds": [ORIGIN],
        "ddl": [
            {
                "isRlsEnabled": false,
                "name": "users",
                "entityType": "tables",
                "schema": "public"
            },
            {
                "type": "integer",
                "typeSchema": null,
                "notNull": true,
                "dimensions": 0,
                "default": null,
                "generated": null,
                "identity": null,
                "name": "id",
                "entityType": "columns",
                "schema": "public",
                "table": "users"
            },
            {
                "type": "varchar",
                "typeSchema": null,
                "notNull": false,
                "dimensions": 0,
                "default": null,
                "generated": null,
                "identity": null,
                "name": "email",
                "entityType": "columns",
                "schema": "public",
                "table": "users"
            },
            {
                "columns": ["id"],
                "nameExplicit": false,
                "name": "users_pkey",
                "schema": "public",
                "table": "users",
                "entityType": "pks"
            }
        ],
        "renames": []
    });
    assert_eq!(snapshot_file(&Schema::new().table(users)), expected);
}

// Reading it as a snapshot without the unknown parts would lose them.
#[test]
fn a_snapshot_of_another_format_is_not_read() {
    let file = json!({
        "version": "10",
        "dialect": "postgres",
        "id": "an-id",
        "prevIds": [ORIGIN],
        "ddl": [],
        "renames": []
    });

    let error = Snapshot::from_json(&file.to_string()).unwrap_err();
    assert!(
        error
            .to_string()
            .starts_with("unknown variant `10`, expected `8`"),
        "{error}"
    );
}

#[test]
fn every_schema_but_public_is_listed_once() {
    #[derive(Table)]
    #[table(schema = "shop", name = "orders")]
    struct Order {
        id: i64,
    }

    #[derive(Table)]
    #[table(schema = "shop", name = "lines")]
    struct Line {
        id: i64,
    }

    #[derive(Table)]
    #[table(schema = "public", name = "outbox")]
    struct OutboxEvent {
        id: i64,
    }

    #[derive(Table)]
    #[table(name = "inbox")]
    struct InboxEvent {
        id: i64,
    }

    let schema = Schema::new()
        .table(orders)
        .table(lines)
        .table(outbox)
        .table(inbox);
    assert_eq!(
        entries(&schema, "schemas"),
        [json!({ "entityType": "schemas", "name": "shop" })]
    );
    assert_eq!(
        field_of_entries(&schema, "tables", "schema"),
        ["shop", "shop", "public", "public"]
    );
    assert_eq!(
        field_of_entries(&schema, "columns", "schema"),
        ["shop", "shop", "public", "public"]
    );
}

#[test]
fn a_column_has_its_type_dimensions_and_default() {
    #[derive(Table)]
    #[table(name = "samples")]
    struct Sample {
        // Both spellings are one type, so changing one to the other is no change.
        #[column(sql_type = "numeric(6, 2)")]
        spaced: f64,
        #[column(sql_type = "timestamp (3) with time zone")]
        created_at: String,
        #[column(default = vec!["new".to_owned()])]
        tags: Vec<String>,
        grid: Vec<Vec<i32>>,
        #[column(default = sql!("now()"))]
        label: String,
    }

    let schema = Schema::new().table(samples);
    assert_eq!(
        field_of_entries(&schema, "columns", "type"),
        [
            "numeric(6,2)",
            "timestamp(3) with time zone",
            "text",
            "integer",
            "text"
        ]
    );
    assert_eq!(
        field_of_entries(&schema, "columns", "dimensions"),
        [0, 0, 1, 2, 0]
    );
    assert_eq!(
        field_of_entries(&schema, "columns", "default"),
        [
            json!(null),
            json!(null),
            json!("'{new}'"),
            json!(null),
            json!("now()")
        ]
    );
}

#[derive(Table)]
#[table(name = "memberships")]
struct Membership {
    #[column(primary_key)]
    group_id: i64,
    role: String,
    #[column(primary_key)]
    user_id: i64,
}

#[test]
fn several_primary_key_columns_are_one_key_in_field_order() {
    let schema = Schema::new().table(memberships);

    assert_eq!(
        entries(&schema, "pks"),
        [json!({
            "entityType": "pks",
            "schema": "public",
            "table": "memberships",
            "name": "memberships_pkey",
            "nameExplicit": false,
            "columns": ["group_id", "user_id"],
        })]
    );
}

#[test]
fn a_primary_key_can_have_a_name() {
    let schema = Schema::new().table(define(memberships).primary_key_name("members_pk"));

    assert_eq!(field_of_entries(&schema, "pks", "name"), ["members_pk"]);
    assert_eq!(field_of_entries(&schema, "pks", "nameExplicit"), [true]);
}

#[test]
fn a_table_without_a_primary_key_has_no_entry_for_one() {
    #[derive(Table)]
    #[table(name = "logs")]
    struct Log {
        line: String,
    }

    assert!(entries(&Schema::new().table(logs), "pks").is_empty());
}

/// Stored as text, by a hand-written impl that does not name its Postgres type.
#[derive(Clone)]
struct Code(String);

impl IntoValue for Code {
    fn into_value(self) -> Value {
        Value::Text(self.0)
    }
}

impl FromValue for Code {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        String::from_value(value).map(Self)
    }
}

// drizzle-orm/type-tests/pg/tables.ts:448 and :450
#[test]
fn a_column_without_a_sql_type_is_refused() {
    #[derive(Table)]
    #[table(schema = "shop", name = "countries")]
    struct Country {
        #[column(sql_type = "varchar(10)")]
        code: Code,
        #[column(name = "old_code")]
        former_code: Code,
        other_codes: Vec<Code>,
    }

    assert_eq!(
        error_of(&Schema::new().table(countries)),
        "the schema cannot be migrated:\n\
         - column `shop.countries.old_code` has no Postgres type: \
         add `#[column(sql_type = \"..\")]`, or `SQL_TYPE` to the `IntoValue` impl of its Rust type\n\
         - column `shop.countries.other_codes` has no Postgres type: \
         add `#[column(sql_type = \"..\")]`, or `SQL_TYPE` to the `IntoValue` impl of its Rust type"
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:1687, and two tables of one name
#[test]
fn a_name_used_twice_is_refused() {
    #[derive(Table)]
    #[table(name = "users", ident = users)]
    struct User {
        id: i64,
        #[column(name = "id")]
        other_id: i64,
    }

    #[derive(Table)]
    #[table(schema = "public", name = "users", ident = same_users)]
    struct SameUser {
        name: String,
    }

    assert_eq!(
        error_of(&Schema::new().table(users).table(same_users)),
        "the schema cannot be migrated:\n\
         - table `public.users` has two columns named `id`\n\
         - table `public.users` is listed twice"
    );
}

#[test]
fn a_name_for_a_missing_primary_key_is_refused() {
    #[derive(Table)]
    #[table(name = "logs")]
    struct Log {
        line: String,
    }

    assert_eq!(
        error_of(&Schema::new().table(define(logs).primary_key_name("logs_pk"))),
        "the schema cannot be migrated:\n\
         - table `public.logs` has no primary key to name: \
         add `#[column(primary_key)]` to its columns"
    );
}

// The keys of `generated` are those of `drizzle-kit/src/dialects/postgres/ddl.ts:40`.
#[test]
fn a_generated_column_has_its_expression() {
    #[derive(Table)]
    #[table(schema = "crm", name = "users")]
    struct User {
        email: String,
        #[column(generated = sql!("split_part({}, {}, 2)", users.email, "@"))]
        email_domain: String,
    }

    assert_eq!(
        field_of_entries(&Schema::new().table(users), "columns", "generated"),
        [
            json!(null),
            json!({ "as": r#"split_part("crm"."users"."email", '@', 2)"#, "type": "stored" }),
        ]
    );
}

// The next snapshot would be written without them, as if nobody had set them.
#[test]
fn a_snapshot_with_an_unknown_field_is_an_error() {
    #[derive(Table)]
    #[table(name = "users")]
    struct User {
        id: i32,
    }
    let no_migration = "00000000-0000-0000-0000-000000000000";
    let snapshot = Snapshot::new(&Schema::new().table(users), "id", [no_migration]).unwrap();
    let json = snapshot.to_json().unwrap();
    Snapshot::from_json(&json).unwrap();

    for known in ["\"version\"", "\"entityType\""] {
        let unknown = json.replacen(known, &format!("\"new\": 1, {known}"), 1);
        let error = Snapshot::from_json(&unknown).unwrap_err().to_string();
        assert!(error.starts_with("unknown field `new`"), "{error}");
    }
}
