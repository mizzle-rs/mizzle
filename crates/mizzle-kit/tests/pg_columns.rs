//! Adding, renaming, changing and removing columns, ported from Drizzle's
//! `drizzle-kit/tests/postgres/pg-columns.test.ts`. Its two cases of array columns,
//! `:780` and `:808`, are in `pg_array.rs`.

mod migration;

use jiff::Timestamp;
use jiff::civil::DateTime;
use migration::{create, migrate, migrate_rows, migrate_with_renames};
use mizzle::prelude::*;
use mizzle::{Index, References, ReferentialAction, Schema, define};
use mizzle_kit::Rename;
use serde_json::Value as Json;
use uuid::Uuid;

#[derive(Table)]
#[table(name = "users", ident = users_with_id)]
struct UserWithId {
    #[column(primary_key, sql_type = "serial")]
    id: i32,
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:60
#[tokio::test]
async fn add_columns_1() {
    #[derive(Table)]
    #[table(name = "users")]
    struct User {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        name: Option<String>,
    }

    assert_eq!(
        migrate(
            &Schema::new().table(users_with_id),
            &Schema::new().table(users)
        )
        .await,
        ["ALTER TABLE \"users\" ADD COLUMN \"name\" text;"]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:84
#[tokio::test]
async fn add_columns_2() {
    #[derive(Table)]
    #[table(name = "users")]
    struct User {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        name: Option<String>,
        email: Option<String>,
    }

    assert_eq!(
        migrate(
            &Schema::new().table(users_with_id),
            &Schema::new().table(users)
        )
        .await,
        [
            "ALTER TABLE \"users\" ADD COLUMN \"name\" text;",
            "ALTER TABLE \"users\" ADD COLUMN \"email\" text;",
        ]
    );
}

#[derive(Table)]
#[table(name = "table", ident = without_key)]
struct WithoutKey {
    id1: Option<i32>,
    id2: Option<i32>,
}

#[derive(Table)]
#[table(name = "table", ident = with_key)]
struct WithKey {
    #[column(primary_key)]
    id1: i32,
    #[column(primary_key)]
    id2: i32,
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:386. The columns also become
// `not null`, which `add primary key` does on its own.
#[tokio::test]
async fn alter_table_add_composite_pk() {
    assert_eq!(
        migrate(
            &Schema::new().table(without_key),
            &Schema::new().table(with_key)
        )
        .await,
        ["ALTER TABLE \"table\" ADD PRIMARY KEY (\"id1\",\"id2\");"]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:454
#[tokio::test]
async fn with_composite_pks_1() {
    #[derive(Table)]
    #[table(name = "table", ident = with_text)]
    struct WithText {
        #[column(primary_key)]
        id1: i32,
        #[column(primary_key)]
        id2: i32,
        text: Option<String>,
    }

    let from = Schema::new().table(define(with_key).primary_key_name("compositePK"));
    let to = Schema::new().table(define(with_text).primary_key_name("compositePK"));
    assert_eq!(
        migrate(&from, &to).await,
        ["ALTER TABLE \"table\" ADD COLUMN \"text\" text;"]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:480
#[tokio::test]
async fn with_composite_pks_2() {
    let to = Schema::new().table(define(with_key).primary_key_name("compositePK"));
    assert_eq!(
        migrate(&Schema::new().table(without_key), &to).await,
        ["ALTER TABLE \"table\" ADD CONSTRAINT \"compositePK\" PRIMARY KEY(\"id1\",\"id2\");"]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:538
#[tokio::test]
async fn create_composite_primary_key() {
    assert_eq!(
        create(&Schema::new().table(with_key)).await,
        [
            "CREATE TABLE \"table\" (\n\t\"id1\" integer,\n\t\"id2\" integer,\n\tCONSTRAINT \"table_pkey\" PRIMARY KEY(\"id1\",\"id2\")\n);\n"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:706
#[tokio::test]
async fn varchar_and_text_default_values_escape_single_quotes() {
    #[derive(Table)]
    #[table(name = "users")]
    struct User {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        #[column(default = Some("escape's quotes".to_owned()))]
        text: Option<String>,
        #[column(sql_type = "varchar", default = Some("escape's quotes".to_owned()))]
        varchar: Option<String>,
    }

    assert_eq!(
        migrate(
            &Schema::new().table(users_with_id),
            &Schema::new().table(users)
        )
        .await,
        [
            "ALTER TABLE \"users\" ADD COLUMN \"text\" text DEFAULT 'escape''s quotes';",
            "ALTER TABLE \"users\" ADD COLUMN \"varchar\" varchar DEFAULT 'escape''s quotes';",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:737. The columns are `not null`
// here, because each has a value that is not an `Option`.
#[tokio::test]
async fn add_columns_with_defaults() {
    #[derive(Table)]
    #[table(name = "users")]
    struct User {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        #[column(default = "")]
        text1: String,
        #[column(default = "text")]
        text2: String,
        #[column(default = 10)]
        int1: i32,
        #[column(default = 0)]
        int2: i32,
        #[column(default = -10)]
        int3: i32,
        #[column(default = true)]
        bool1: bool,
        #[column(default = false)]
        bool2: bool,
    }

    assert_eq!(
        migrate(
            &Schema::new().table(users_with_id),
            &Schema::new().table(users)
        )
        .await,
        [
            "ALTER TABLE \"users\" ADD COLUMN \"text1\" text DEFAULT '' NOT NULL;",
            "ALTER TABLE \"users\" ADD COLUMN \"text2\" text DEFAULT 'text' NOT NULL;",
            "ALTER TABLE \"users\" ADD COLUMN \"int1\" integer DEFAULT 10 NOT NULL;",
            "ALTER TABLE \"users\" ADD COLUMN \"int2\" integer DEFAULT 0 NOT NULL;",
            "ALTER TABLE \"users\" ADD COLUMN \"int3\" integer DEFAULT -10 NOT NULL;",
            "ALTER TABLE \"users\" ADD COLUMN \"bool1\" boolean DEFAULT true NOT NULL;",
            "ALTER TABLE \"users\" ADD COLUMN \"bool2\" boolean DEFAULT false NOT NULL;",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:1416, :1467 and :1569, which name
// the columns in three ways. Here a column is named after its field.
#[tokio::test]
async fn same_column_names_in_two_tables() {
    #[derive(Table)]
    #[table(name = "departments")]
    struct Department {
        #[column(primary_key)]
        id: i32,
    }
    #[derive(Table)]
    #[table(name = "user_has_department_filter", ident = filters)]
    struct Filter {
        #[column(primary_key)]
        user_id: i32,
        #[column(primary_key)]
        department_id: i32,
    }
    #[derive(Table)]
    #[table(name = "users")]
    struct User {
        #[column(primary_key)]
        id: i32,
        department_id: Option<i32>,
    }

    let filters_definition = define(filters)
        .foreign_key(filters.user_id, users.id)
        .foreign_key(filters.department_id, departments.id);
    let users_definition = define(users).foreign_key(
        users.department_id,
        References::to(departments.id).on_delete(ReferentialAction::SetNull),
    );
    let schema = Schema::new()
        .table(departments)
        .table(filters_definition)
        .table(users_definition);

    assert_eq!(
        create(&schema).await,
        [
            "CREATE TABLE \"departments\" (\n\t\"id\" integer PRIMARY KEY\n);\n",
            "CREATE TABLE \"user_has_department_filter\" (\n\t\"user_id\" integer,\n\t\"department_id\" integer,\n\tCONSTRAINT \"user_has_department_filter_pkey\" PRIMARY KEY(\"user_id\",\"department_id\")\n);\n",
            "CREATE TABLE \"users\" (\n\t\"id\" integer PRIMARY KEY,\n\t\"department_id\" integer\n);\n",
            "ALTER TABLE \"user_has_department_filter\" ADD CONSTRAINT \"user_has_department_filter_user_id_users_id_fkey\" FOREIGN KEY (\"user_id\") REFERENCES \"users\"(\"id\");",
            "ALTER TABLE \"user_has_department_filter\" ADD CONSTRAINT \"user_has_department_filter_department_id_departments_id_fkey\" FOREIGN KEY (\"department_id\") REFERENCES \"departments\"(\"id\");",
            "ALTER TABLE \"users\" ADD CONSTRAINT \"users_department_id_departments_id_fkey\" FOREIGN KEY (\"department_id\") REFERENCES \"departments\"(\"id\") ON DELETE SET NULL;",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:562
#[tokio::test]
async fn add_multiple_constraints_1() {
    #[derive(Table)]
    #[table(name = "t1")]
    struct T1 {
        #[column(primary_key)]
        id: Uuid,
    }
    #[derive(Table)]
    #[table(name = "t2")]
    struct T2 {
        #[column(primary_key)]
        id: Uuid,
    }
    #[derive(Table)]
    #[table(name = "t3")]
    struct T3 {
        #[column(primary_key)]
        id: Uuid,
    }
    #[derive(Table)]
    #[table(name = "ref1")]
    struct Ref1 {
        id1: Option<Uuid>,
        id2: Option<Uuid>,
        id3: Option<Uuid>,
    }

    let tables = Schema::new().table(t1).table(t2).table(t3);
    let from = tables.clone().table(
        define(ref1)
            .foreign_key(ref1.id1, t1.id)
            .foreign_key(ref1.id2, t2.id)
            .foreign_key(ref1.id3, t3.id),
    );
    let to = tables.table(
        define(ref1)
            .foreign_key(
                ref1.id1,
                References::to(t1.id).on_delete(ReferentialAction::Cascade),
            )
            .foreign_key(
                ref1.id2,
                References::to(t2.id).on_delete(ReferentialAction::SetNull),
            )
            .foreign_key(
                ref1.id3,
                References::to(t3.id).on_delete(ReferentialAction::Cascade),
            ),
    );
    assert_eq!(
        migrate(&from, &to).await,
        [
            "ALTER TABLE \"ref1\" DROP CONSTRAINT \"ref1_id1_t1_id_fkey\", ADD CONSTRAINT \"ref1_id1_t1_id_fkey\" FOREIGN KEY (\"id1\") REFERENCES \"t1\"(\"id\") ON DELETE CASCADE;",
            "ALTER TABLE \"ref1\" DROP CONSTRAINT \"ref1_id2_t2_id_fkey\", ADD CONSTRAINT \"ref1_id2_t2_id_fkey\" FOREIGN KEY (\"id2\") REFERENCES \"t2\"(\"id\") ON DELETE SET NULL;",
            "ALTER TABLE \"ref1\" DROP CONSTRAINT \"ref1_id3_t3_id_fkey\", ADD CONSTRAINT \"ref1_id3_t3_id_fkey\" FOREIGN KEY (\"id3\") REFERENCES \"t3\"(\"id\") ON DELETE CASCADE;",
        ]
    );
}

#[derive(Table)]
#[table(name = "t1", ident = unique_ids)]
struct UniqueIds {
    id1: Option<Uuid>,
    id2: Option<Uuid>,
    id3: Option<Uuid>,
}

fn unique_ids_table() -> Schema {
    Schema::new().table(
        define(unique_ids)
            .unique(unique_ids.id1)
            .unique(unique_ids.id2)
            .unique(unique_ids.id3),
    )
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:615
#[tokio::test]
async fn add_multiple_constraints_2() {
    #[derive(Table)]
    #[table(name = "ref1")]
    struct Ref1 {
        id1: Option<Uuid>,
        id2: Option<Uuid>,
        id3: Option<Uuid>,
    }

    let from = unique_ids_table().table(
        define(ref1)
            .foreign_key(ref1.id1, unique_ids.id1)
            .foreign_key(ref1.id2, unique_ids.id2)
            .foreign_key(ref1.id3, unique_ids.id3),
    );
    let to = unique_ids_table().table(
        define(ref1)
            .foreign_key(
                ref1.id1,
                References::to(unique_ids.id1).on_delete(ReferentialAction::Cascade),
            )
            .foreign_key(
                ref1.id2,
                References::to(unique_ids.id2).on_delete(ReferentialAction::SetNull),
            )
            .foreign_key(
                ref1.id3,
                References::to(unique_ids.id3).on_delete(ReferentialAction::Cascade),
            ),
    );
    assert_eq!(
        migrate(&from, &to).await,
        [
            "ALTER TABLE \"ref1\" DROP CONSTRAINT \"ref1_id1_t1_id1_fkey\", ADD CONSTRAINT \"ref1_id1_t1_id1_fkey\" FOREIGN KEY (\"id1\") REFERENCES \"t1\"(\"id1\") ON DELETE CASCADE;",
            "ALTER TABLE \"ref1\" DROP CONSTRAINT \"ref1_id2_t1_id2_fkey\", ADD CONSTRAINT \"ref1_id2_t1_id2_fkey\" FOREIGN KEY (\"id2\") REFERENCES \"t1\"(\"id2\") ON DELETE SET NULL;",
            "ALTER TABLE \"ref1\" DROP CONSTRAINT \"ref1_id3_t1_id3_fkey\", ADD CONSTRAINT \"ref1_id3_t1_id3_fkey\" FOREIGN KEY (\"id3\") REFERENCES \"t1\"(\"id3\") ON DELETE CASCADE;",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:655
#[tokio::test]
async fn add_multiple_constraints_3() {
    #[derive(Table)]
    #[table(name = "ref1")]
    struct Ref1 {
        id: Option<Uuid>,
    }
    #[derive(Table)]
    #[table(name = "ref2")]
    struct Ref2 {
        id: Option<Uuid>,
    }
    #[derive(Table)]
    #[table(name = "ref3")]
    struct Ref3 {
        id: Option<Uuid>,
    }

    let from = unique_ids_table()
        .table(define(ref1).foreign_key(ref1.id, unique_ids.id1))
        .table(define(ref2).foreign_key(ref2.id, unique_ids.id2))
        .table(define(ref3).foreign_key(ref3.id, unique_ids.id3));
    let to = unique_ids_table()
        .table(define(ref1).foreign_key(
            ref1.id,
            References::to(unique_ids.id1).on_delete(ReferentialAction::Cascade),
        ))
        .table(define(ref2).foreign_key(
            ref2.id,
            References::to(unique_ids.id2).on_delete(ReferentialAction::SetNull),
        ))
        .table(define(ref3).foreign_key(
            ref3.id,
            References::to(unique_ids.id3).on_delete(ReferentialAction::Cascade),
        ));
    assert_eq!(
        migrate(&from, &to).await,
        [
            "ALTER TABLE \"ref1\" DROP CONSTRAINT \"ref1_id_t1_id1_fkey\", ADD CONSTRAINT \"ref1_id_t1_id1_fkey\" FOREIGN KEY (\"id\") REFERENCES \"t1\"(\"id1\") ON DELETE CASCADE;",
            "ALTER TABLE \"ref2\" DROP CONSTRAINT \"ref2_id_t1_id2_fkey\", ADD CONSTRAINT \"ref2_id_t1_id2_fkey\" FOREIGN KEY (\"id\") REFERENCES \"t1\"(\"id2\") ON DELETE SET NULL;",
            "ALTER TABLE \"ref3\" DROP CONSTRAINT \"ref3_id_t1_id3_fkey\", ADD CONSTRAINT \"ref3_id_t1_id3_fkey\" FOREIGN KEY (\"id\") REFERENCES \"t1\"(\"id3\") ON DELETE CASCADE;",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:1622
#[tokio::test]
async fn issue_6045_drop_column_with_index() {
    #[derive(Table)]
    #[table(name = "notes")]
    struct Note {
        #[column(primary_key)]
        id: Uuid,
    }
    #[derive(Table)]
    #[table(name = "tags")]
    struct Tag {
        #[column(primary_key)]
        id: Uuid,
        #[column(name = "authorId")]
        author_id: Option<Uuid>,
        #[column(sql_type = "varchar")]
        name: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "notes_to_tags", ident = before)]
    struct Before {
        #[column(primary_key, name = "noteId")]
        note_id: Uuid,
        #[column(primary_key, name = "tagAuthorId")]
        tag_author_id: Uuid,
        #[column(primary_key, name = "tagName", sql_type = "varchar")]
        tag_name: String,
    }
    #[derive(Table)]
    #[table(name = "notes_to_tags", ident = after)]
    struct After {
        #[column(primary_key, name = "noteId")]
        note_id: Uuid,
        #[column(primary_key, name = "tagId")]
        tag_id: Uuid,
    }

    let tables = Schema::new()
        .table(notes)
        .table(define(tags).unique((tags.author_id, tags.name)));
    let from = tables.clone().table(
        define(before)
            .primary_key_name("notes_to_tags_id")
            .index(
                Index::on((before.tag_author_id, before.tag_name)).name("notes_to_tags_tagId_idx"),
            )
            .foreign_key(
                before.note_id,
                References::to(notes.id)
                    .on_delete(ReferentialAction::Cascade)
                    .on_update(ReferentialAction::Cascade),
            )
            .foreign_key(
                (before.tag_author_id, before.tag_name),
                References::to((tags.author_id, tags.name)).name("notes_to_tags_foreignKey"),
            ),
    );
    let to = tables.table(
        define(after)
            .primary_key_name("notes_to_tags_id")
            .index(Index::on(after.tag_id).name("notes_to_tags_tagId_idx"))
            .foreign_key(
                after.note_id,
                References::to(notes.id)
                    .on_delete(ReferentialAction::Cascade)
                    .on_update(ReferentialAction::Cascade),
            )
            .foreign_key(
                after.tag_id,
                References::to(tags.id)
                    .on_delete(ReferentialAction::Cascade)
                    .on_update(ReferentialAction::Cascade),
            ),
    );
    assert_eq!(
        migrate(&from, &to).await,
        [
            "ALTER TABLE \"notes_to_tags\" DROP CONSTRAINT \"notes_to_tags_foreignKey\";",
            "ALTER TABLE \"notes_to_tags\" ADD COLUMN \"tagId\" uuid;",
            "ALTER TABLE \"notes_to_tags\" DROP COLUMN \"tagAuthorId\";",
            "ALTER TABLE \"notes_to_tags\" DROP COLUMN \"tagName\";",
            "ALTER TABLE \"notes_to_tags\" ADD CONSTRAINT \"notes_to_tags_id\" PRIMARY KEY(\"noteId\",\"tagId\");",
            "CREATE INDEX \"notes_to_tags_tagId_idx\" ON \"notes_to_tags\" (\"tagId\");",
            "ALTER TABLE \"notes_to_tags\" ADD CONSTRAINT \"notes_to_tags_tagId_tags_id_fkey\" FOREIGN KEY (\"tagId\") REFERENCES \"tags\"(\"id\") ON DELETE CASCADE ON UPDATE CASCADE;",
        ]
    );
}

#[derive(Table)]
#[table(name = "table1", ident = with_text)]
struct WithText {
    column1: Option<String>,
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:185
#[tokio::test]
async fn alter_column_type_to_custom_type() {
    #[derive(Table)]
    #[table(name = "table1", ident = with_varchar)]
    struct WithVarchar {
        #[column(sql_type = "varchar(256)")]
        column1: Option<String>,
    }

    assert_eq!(
        migrate(
            &Schema::new().table(with_varchar),
            &Schema::new().table(with_text)
        )
        .await,
        [
            "ALTER TABLE \"table1\" ALTER COLUMN \"column1\" SET DATA TYPE text USING \"column1\"::text;"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:220
#[tokio::test]
async fn alter_text_type_to_jsonb_type() {
    #[derive(Table)]
    #[table(name = "table1", ident = with_json)]
    struct WithJson {
        column1: Option<Json>,
    }

    let (statements, rows) = migrate_rows(
        &Schema::new().table(with_text),
        &Schema::new().table(with_json),
        "insert into table1 values ('{\"b\":2}')",
        "select column1 ->> 'b' from table1",
    )
    .await;
    assert_eq!(
        statements,
        [
            "ALTER TABLE \"table1\" ALTER COLUMN \"column1\" SET DATA TYPE jsonb USING \"column1\"::jsonb;"
        ]
    );
    assert_eq!(rows, ["2"]);
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:256
#[tokio::test]
async fn alter_text_type_to_timestamp_type() {
    #[derive(Table)]
    #[table(name = "table1", ident = with_timestamp)]
    struct WithTimestamp {
        column1: Option<Timestamp>,
    }

    let (statements, rows) = migrate_rows(
        &Schema::new().table(with_text),
        &Schema::new().table(with_timestamp),
        "insert into table1 values ('2024-01-01 09:00:00.123456')",
        "select column1::timestamp from table1",
    )
    .await;
    assert_eq!(
        statements,
        [
            "ALTER TABLE \"table1\" ALTER COLUMN \"column1\" SET DATA TYPE timestamp with time zone USING \"column1\"::timestamp with time zone;"
        ]
    );
    assert_eq!(rows, ["2024-01-01 09:00:00.123456"]);
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:332, which Drizzle skips: its migration
// fails, because it does not drop the foreign keys. The skipped test expects no `USING`,
// and does not drop the default and the sequence of the serial.
#[tokio::test]
async fn alter_integer_type_to_text_type_with_fk_constraints() {
    #[derive(Table)]
    #[table(name = "sessions")]
    struct Session {
        #[column(primary_key)]
        id: String,
        user_id: i32,
    }
    #[derive(Table)]
    #[table(name = "content")]
    struct Content {
        #[column(primary_key)]
        id: String,
        user_id: i32,
    }
    #[derive(Table)]
    #[table(name = "users", ident = text_users)]
    struct TextUser {
        #[column(primary_key)]
        id: String,
    }
    #[derive(Table)]
    #[table(name = "sessions", ident = text_sessions)]
    struct TextSession {
        #[column(primary_key)]
        id: String,
        user_id: String,
    }
    #[derive(Table)]
    #[table(name = "content", ident = text_content)]
    struct TextContent {
        #[column(primary_key)]
        id: String,
        user_id: String,
    }

    let from = Schema::new()
        .table(users_with_id)
        .table(define(sessions).foreign_key(sessions.user_id, users_with_id.id))
        .table(define(content).foreign_key(content.user_id, users_with_id.id));
    let to = Schema::new()
        .table(text_users)
        .table(define(text_sessions).foreign_key(text_sessions.user_id, text_users.id))
        .table(define(text_content).foreign_key(text_content.user_id, text_users.id));
    let (statements, rows) = migrate_rows(
        &from,
        &to,
        "insert into users values (1); insert into sessions values (1, 1); \
         insert into content values (1, 1)",
        "select user_id from sessions union all select user_id from content",
    )
    .await;
    assert_eq!(
        statements,
        [
            "ALTER TABLE \"sessions\" DROP CONSTRAINT \"sessions_user_id_users_id_fkey\";",
            "ALTER TABLE \"content\" DROP CONSTRAINT \"content_user_id_users_id_fkey\";",
            "ALTER TABLE \"users\" ALTER COLUMN \"id\" DROP DEFAULT;",
            "DROP SEQUENCE \"users_id_seq\";",
            "ALTER TABLE \"users\" ALTER COLUMN \"id\" SET DATA TYPE text USING \"id\"::text;",
            "ALTER TABLE \"sessions\" ALTER COLUMN \"user_id\" SET DATA TYPE text USING \"user_id\"::text;",
            "ALTER TABLE \"content\" ALTER COLUMN \"user_id\" SET DATA TYPE text USING \"user_id\"::text;",
            "ALTER TABLE \"sessions\" ADD CONSTRAINT \"sessions_user_id_users_id_fkey\" FOREIGN KEY (\"user_id\") REFERENCES \"users\"(\"id\");",
            "ALTER TABLE \"content\" ADD CONSTRAINT \"content_user_id_users_id_fkey\" FOREIGN KEY (\"user_id\") REFERENCES \"users\"(\"id\");",
        ]
    );
    assert_eq!(rows, ["1", "1"]);
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:293
#[tokio::test]
async fn alter_text_type_to_enum_type() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "role")]
    enum Role {
        Admin,
        Participant,
    }
    #[derive(Table)]
    #[table(name = "table1", ident = before)]
    struct Before {
        column1: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "table1", ident = after)]
    struct After {
        column1: Option<Role>,
    }

    let (statements, rows) = migrate_rows(
        &Schema::new().table(before),
        &Schema::new().table(after),
        "insert into table1 values ('admin')",
        "select column1 from table1",
    )
    .await;
    assert_eq!(
        statements,
        [
            "CREATE TYPE \"role\" AS ENUM('admin', 'participant');",
            "ALTER TABLE \"table1\" ALTER COLUMN \"column1\" SET DATA TYPE \"role\" USING \"column1\"::\"role\";",
        ]
    );
    assert_eq!(rows, ["admin"]);
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:1272 and :1307, which check that a second
// migration is empty
#[tokio::test]
async fn no_diff_for_enums_and_custom_types_in_different_schemas() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "no_diff_for_enums", name = "my_schema_enum")]
    enum SchemaEnum {
        A,
        B,
        C,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "my_enum")]
    enum MyEnum {
        A,
        B,
        C,
    }
    #[derive(Table)]
    #[table(schema = "no_diff_for_enums", name = "my_schema_table")]
    struct SchemaRow {
        #[column(default = Some(SchemaEnum::A))]
        one: Option<SchemaEnum>,
        #[column(default = Some(vec![SchemaEnum::A]))]
        many: Option<Vec<SchemaEnum>>,
        #[column(default = Some(vec![]))]
        none: Option<Vec<SchemaEnum>>,
        #[column(
            sql_type = "tsvector",
            default = sql!("to_tsvector('english'::regconfig, 'The Fat Rats'::text)")
        )]
        custom_type: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "table")]
    struct PublicRow {
        #[column(default = Some(MyEnum::A))]
        one: Option<MyEnum>,
        #[column(default = Some(vec![MyEnum::A, MyEnum::B]))]
        many: Option<Vec<MyEnum>>,
        #[column(default = Some(vec![]))]
        none: Option<Vec<MyEnum>>,
        #[column(
            sql_type = "tsvector",
            default = sql!("to_tsvector('english'::regconfig, 'The Fat Rats'::text)")
        )]
        custom_type: Option<String>,
    }

    let schema = Schema::new().table(my_schema_table).table(table);
    assert_eq!(migrate(&schema, &schema).await, Vec::<String>::new());
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:836 and :903, which have the same tables.
// The second one has a row.
#[tokio::test]
async fn add_not_null_to_a_column() {
    #[derive(Table)]
    #[table(name = "User", ident = before)]
    struct Before {
        #[column(primary_key)]
        id: String,
        name: Option<String>,
        email: Option<String>,
        #[column(sql_type = "timestamp(3)", name = "emailVerified")]
        email_verified: Option<DateTime>,
        #[column(sql_type = "timestamp(3)", name = "createdAt", default = sql!("CURRENT_TIMESTAMP"))]
        created_at: DateTime,
        #[column(sql_type = "timestamp(3)", name = "updatedAt")]
        updated_at: DateTime,
    }
    #[derive(Table)]
    #[table(name = "User", ident = after)]
    struct After {
        #[column(primary_key)]
        id: String,
        name: Option<String>,
        email: String,
        #[column(sql_type = "timestamp(3)", name = "emailVerified")]
        email_verified: Option<DateTime>,
        #[column(sql_type = "timestamp(3)", name = "createdAt", default = sql!("CURRENT_TIMESTAMP"))]
        created_at: DateTime,
        #[column(sql_type = "timestamp(3)", name = "updatedAt")]
        updated_at: DateTime,
    }

    let email_key = "User_email_key";
    let (statements, rows) = migrate_rows(
        &Schema::new()
            .table(define(before).index(Index::on(before.email).unique().name(email_key))),
        &Schema::new().table(define(after).index(Index::on(after.email).unique().name(email_key))),
        "insert into \"User\" (id, email, \"updatedAt\") \
         values ('str', 'email@gmail', '2025-04-29 09:20:39')",
        "select email from \"User\"",
    )
    .await;
    assert_eq!(
        statements,
        ["ALTER TABLE \"User\" ALTER COLUMN \"email\" SET NOT NULL;"]
    );
    assert_eq!(rows, ["email@gmail"]);
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:1091
#[tokio::test]
async fn defaults_timestamptz_with_precision() {
    const BEFORE: Timestamp = Timestamp::constant(1_702_386_000, 123_456_000);
    const AFTER: Timestamp = Timestamp::constant(1_702_386_000, 123_455_000);

    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        #[column(sql_type = "timestamp(6) with time zone", default = Some(BEFORE))]
        time: Option<Timestamp>,
        #[column(sql_type = "timestamp(6) with time zone", default = Some(BEFORE))]
        time2: Option<Timestamp>,
    }
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        #[column(sql_type = "timestamp(6) with time zone", default = Some(AFTER))]
        time: Option<Timestamp>,
        #[column(sql_type = "timestamp(6) with time zone", default = Some(BEFORE))]
        time2: Option<Timestamp>,
    }

    assert_eq!(
        migrate(&Schema::new().table(before), &Schema::new().table(after)).await,
        [
            "ALTER TABLE \"users\" ALTER COLUMN \"time\" SET DEFAULT '2023-12-12 13:00:00.123455+00';"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:1366
#[tokio::test]
async fn alter_text_to_timestamp() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        name: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        name: Option<DateTime>,
    }

    assert_eq!(
        migrate(&Schema::new().table(before), &Schema::new().table(after)).await,
        [
            "ALTER TABLE \"users\" ALTER COLUMN \"name\" SET DATA TYPE timestamp USING \"name\"::timestamp;"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:1387. Drizzle leaves the sequence at 1,
// so the next rows get ids that others already have.
#[tokio::test]
async fn alter_integer_type_to_serial_type() {
    #[derive(Table)]
    #[table(name = "table1", ident = before)]
    struct Before {
        col1: Option<i32>,
    }
    #[derive(Table)]
    #[table(name = "table1", ident = after)]
    struct After {
        #[column(sql_type = "serial")]
        col1: i32,
    }
    let (from, to) = (Schema::new().table(before), Schema::new().table(after));
    let insert_and_read = "insert into table1 values (default); select col1 from table1";

    let (statements, rows) = migrate_rows(
        &from,
        &to,
        "insert into table1 values (1), (2)",
        insert_and_read,
    )
    .await;
    assert_eq!(
        statements,
        [
            "CREATE SEQUENCE \"table1_col1_seq\";",
            "ALTER TABLE \"table1\" ALTER COLUMN \"col1\" SET DEFAULT nextval('\"table1_col1_seq\"');",
            "ALTER SEQUENCE \"table1_col1_seq\" OWNED BY \"table1\".\"col1\";",
            "ALTER TABLE \"table1\" ALTER COLUMN \"col1\" SET DATA TYPE int USING \"col1\"::int;",
            "SELECT setval('\"table1_col1_seq\"', (SELECT GREATEST(MAX(\"col1\"), 0) + 1 FROM \"table1\"), false);",
            "ALTER TABLE \"table1\" ALTER COLUMN \"col1\" SET NOT NULL;",
        ]
    );
    assert_eq!(rows, ["1", "2", "3"]);

    let (_, rows) = migrate_rows(&from, &to, "", insert_and_read).await;
    assert_eq!(rows, ["1"]);
}

/// Changes the serial type of a column, with a row before and after it.
async fn assert_serial_change(from: Schema, to: Schema, integer: &str) {
    let (statements, rows) = migrate_rows(
        &from,
        &to,
        "insert into users (name) values ('first')",
        "insert into users (name) values ('second'); \
         select id || ' ' || name from users order by id",
    )
    .await;
    assert_eq!(
        statements,
        [format!(
            "ALTER TABLE \"users\" ALTER COLUMN \"id\" SET DATA TYPE {integer} USING \"id\"::{integer};"
        )]
    );
    assert_eq!(rows, ["1 first", "2 second"]);
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:1771
#[tokio::test]
async fn a_change_between_serial_types_changes_the_integer_type_and_keeps_the_sequence() {
    #[derive(Table)]
    #[table(name = "users", ident = small)]
    struct Small {
        #[column(sql_type = "smallserial")]
        id: i16,
        name: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "users", ident = medium)]
    struct Medium {
        #[column(sql_type = "serial")]
        id: i32,
        name: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "users", ident = big)]
    struct Big {
        #[column(sql_type = "bigserial")]
        id: i64,
        name: Option<String>,
    }
    let smallserial = || Schema::new().table(small);
    let serial = || Schema::new().table(medium);
    let bigserial = || Schema::new().table(big);

    assert_serial_change(serial(), bigserial(), "bigint").await;
    assert_serial_change(serial(), smallserial(), "smallint").await;
    assert_serial_change(bigserial(), serial(), "int").await;
    assert_serial_change(bigserial(), smallserial(), "smallint").await;
    assert_serial_change(smallserial(), serial(), "int").await;
    assert_serial_change(smallserial(), bigserial(), "bigint").await;
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:1797
#[tokio::test]
async fn a_change_from_serial_to_bigserial_in_a_custom_schema() {
    #[derive(Table)]
    #[table(schema = "folder", name = "users", ident = before)]
    struct Before {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
    }
    #[derive(Table)]
    #[table(schema = "folder", name = "users", ident = after)]
    struct After {
        #[column(primary_key, sql_type = "bigserial")]
        id: i64,
    }

    assert_eq!(
        migrate(&Schema::new().table(before), &Schema::new().table(after)).await,
        [
            "ALTER TABLE \"folder\".\"users\" ALTER COLUMN \"id\" SET DATA TYPE bigint USING \"id\"::bigint;"
        ]
    );
}

#[derive(Table)]
#[table(name = "users", ident = users_with_name)]
struct UserWithName {
    #[column(primary_key, sql_type = "serial")]
    id: i32,
    name: Option<String>,
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:112
#[tokio::test]
async fn alter_column_change_name_1() {
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        name1: Option<String>,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(users_with_name),
            &Schema::new().table(after),
            &[Rename::column("public.users.name", "name1")],
        )
        .await,
        ["ALTER TABLE \"users\" RENAME COLUMN \"name\" TO \"name1\";"]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:145
#[tokio::test]
async fn alter_column_change_name_2() {
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        name1: Option<String>,
        email: Option<String>,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(users_with_name),
            &Schema::new().table(after),
            &[Rename::column("public.users.name", "name1")],
        )
        .await,
        [
            "ALTER TABLE \"users\" RENAME COLUMN \"name\" TO \"name1\";",
            "ALTER TABLE \"users\" ADD COLUMN \"email\" text;",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:418
#[tokio::test]
async fn rename_table_rename_column_1() {
    #[derive(Table)]
    #[table(name = "users")]
    struct Before {
        id: Option<i32>,
    }
    #[derive(Table)]
    #[table(name = "users1")]
    struct After {
        id1: Option<i32>,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(users),
            &Schema::new().table(users1),
            &[
                Rename::table("public.users", "users1"),
                Rename::column("public.users1.id", "id1"),
            ],
        )
        .await,
        [
            "ALTER TABLE \"users\" RENAME TO \"users1\";",
            "ALTER TABLE \"users1\" RENAME COLUMN \"id\" TO \"id1\";",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:508
#[tokio::test]
async fn with_composite_pks_3() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        #[column(primary_key)]
        id1: i32,
        #[column(primary_key)]
        id2: i32,
    }
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        #[column(primary_key)]
        id1: i32,
        #[column(primary_key)]
        id3: i32,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(define(before).primary_key_name("compositePK")),
            &Schema::new().table(define(after).primary_key_name("compositePK")),
            &[Rename::column("public.users.id2", "id3")],
        )
        .await,
        ["ALTER TABLE \"users\" RENAME COLUMN \"id2\" TO \"id3\";"]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:1335
#[tokio::test]
async fn column_with_not_null_was_renamed_and_dropped_not_null() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        #[column(sql_type = "varchar")]
        name: String,
    }
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        #[column(sql_type = "varchar")]
        name2: Option<String>,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(before),
            &Schema::new().table(after),
            &[Rename::column("public.users.name", "name2")],
        )
        .await,
        [
            "ALTER TABLE \"users\" RENAME COLUMN \"name\" TO \"name2\";",
            "ALTER TABLE \"users\" ALTER COLUMN \"name2\" DROP NOT NULL;",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:1730
#[tokio::test]
async fn issue_no3826_renaming_column_and_altering_constraint_on_it() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        #[column(primary_key)]
        id: String,
        #[column(sql_type = "varchar(100)")]
        old_name: String,
        customer_id: Option<String>,
        avatar: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        #[column(primary_key)]
        id: String,
        #[column(sql_type = "varchar(100)")]
        new_name: Option<String>,
        customer_id: Option<String>,
        avatar: Option<String>,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(define(before).unique(before.customer_id)),
            &Schema::new().table(define(after).unique(after.customer_id)),
            &[Rename::column("public.users.old_name", "new_name")],
        )
        .await,
        [
            "ALTER TABLE \"users\" RENAME COLUMN \"old_name\" TO \"new_name\";",
            "ALTER TABLE \"users\" ALTER COLUMN \"new_name\" DROP NOT NULL;",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:1887
#[tokio::test]
async fn remove_identity_from_nullable_column() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        #[column(generated_always_as_identity)]
        id: i32,
        name: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        id: Option<i32>,
        name: Option<String>,
    }

    assert_eq!(
        migrate(&Schema::new().table(before), &Schema::new().table(after)).await,
        [
            "ALTER TABLE \"users\" ALTER COLUMN \"id\" DROP IDENTITY;",
            "ALTER TABLE \"users\" ALTER COLUMN \"id\" DROP NOT NULL;",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:1812
#[tokio::test]
async fn issue_no6360() {
    #[derive(Table)]
    #[table(name = "a", ident = before)]
    struct Before {
        #[column(primary_key)]
        id: String,
        user_id: String,
    }
    #[derive(Table)]
    #[table(name = "a", ident = after)]
    struct After {
        #[column(primary_key)]
        id: String,
        org_id: String,
    }
    #[derive(Table)]
    #[table(name = "b", ident = other_before)]
    struct OtherBefore {
        #[column(primary_key)]
        id: String,
        user_id: String,
    }
    #[derive(Table)]
    #[table(name = "b", ident = other_after)]
    struct OtherAfter {
        #[column(primary_key)]
        id: String,
        user_id: Option<String>,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(before).table(other_before),
            &Schema::new().table(after).table(other_after),
            &[Rename::column("public.a.user_id", "org_id")],
        )
        .await,
        [
            "ALTER TABLE \"a\" RENAME COLUMN \"user_id\" TO \"org_id\";",
            "ALTER TABLE \"b\" ALTER COLUMN \"user_id\" DROP NOT NULL;",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:1854
#[tokio::test]
async fn issue_4178() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        #[column(primary_key, generated_always_as_identity)]
        id: i32,
        #[column(sql_type = "varchar(255)")]
        username: String,
        #[column(sql_type = "varchar(255)")]
        email: String,
    }
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        #[column(primary_key)]
        id: i64,
        #[column(sql_type = "varchar(255)")]
        username: String,
        #[column(sql_type = "varchar(255)")]
        email: String,
    }

    let from = define(before).unique(before.username).unique(before.email);
    let to = define(after).unique(after.username).unique(after.email);
    assert_eq!(
        migrate(&Schema::new().table(from), &Schema::new().table(to)).await,
        [
            "ALTER TABLE \"users\" ALTER COLUMN \"id\" DROP IDENTITY;",
            "ALTER TABLE \"users\" ALTER COLUMN \"id\" SET DATA TYPE bigint USING \"id\"::bigint;",
        ]
    );
}
