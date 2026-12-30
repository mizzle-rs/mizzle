//! What a migration does with SQL that casts to an enum which it creates again, because the enum
//! lost a label. Postgres drops no type that a view, a check, an index, a generated column or a
//! default uses, so Drizzle's migration fails. Columns of the enum are in `replaced_enums.rs`.

#![expect(
    dead_code,
    reason = "nothing reads the rows of a table here, only its columns are used"
)]

mod migration;

use migration::{migrate, migrate_with_renames};
use mizzle::prelude::*;
use mizzle::{Index, IntoSchemaTable, Schema, View, define};
use mizzle_kit::Rename;

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "role")]
enum OldRole {
    Admin,
    Guest,
    User,
}

#[derive(Clone, IntoValue, FromValue)]
#[pg_enum(name = "role")]
enum Role {
    Admin,
    User,
}

#[derive(Table)]
#[table(name = "members", ident = old_members)]
struct OldMember {
    kind: OldRole,
}

#[derive(Table)]
#[table(name = "members")]
struct Member {
    kind: Role,
}

/// No column of it has the enum.
#[derive(Table)]
#[table(name = "notes")]
struct Note {
    note: String,
}

#[derive(Table)]
#[table(view, name = "first_roles")]
struct FirstRole {
    is_first: bool,
}

const REPLACE: [&str; 4] = [
    r#"ALTER TABLE "members" ALTER COLUMN "kind" SET DATA TYPE text;"#,
    r#"DROP TYPE "role";"#,
    r#"CREATE TYPE "role" AS ENUM('admin', 'user');"#,
    r#"ALTER TABLE "members" ALTER COLUMN "kind" SET DATA TYPE "role" USING "kind"::"role";"#,
];

/// The statements of the migration that removes the label `guest`, after Postgres ran them.
/// `from` becomes `to` in it.
async fn remove_a_label(from: impl IntoSchemaTable, to: impl IntoSchemaTable) -> Vec<String> {
    let from = Schema::new().table(old_members).table(from);
    let to = Schema::new().table(members).table(to);
    migrate(&from, &to).await
}

/// `before`, the statements that create the enum again, and `after`.
fn around_the_enum<'a>(before: &[&'a str], after: &[&'a str]) -> Vec<&'a str> {
    [before, &REPLACE, after].concat()
}

fn first_role() -> View {
    View::new(
        first_roles,
        sql!("select 'admin'::role < 'user'::role as is_first"),
    )
}

#[tokio::test]
async fn a_view_is_created_again() {
    let views: [fn() -> View; 3] = [
        first_role,
        || {
            let query = sql!("select CAST('admin' AS role) is not null as is_first");
            View::new(first_roles, query)
        },
        || {
            let query = sql!("select '{{admin}}'::\"role\"[] is not null as is_first");
            View::new(first_roles, query)
        },
    ];
    for view in views {
        let from = Schema::new().table(old_members).view(view());
        let to = Schema::new().table(members).view(view());
        let statements = migrate(&from, &to).await;

        let (create, before) = statements.split_last().unwrap();
        let drop = r#"DROP VIEW "first_roles";"#;
        assert_eq!(before, around_the_enum(&[drop], &[]));
        assert!(create.starts_with(r#"CREATE VIEW "first_roles" AS"#));
    }
}

#[tokio::test]
async fn a_check_and_an_index_are_created_again() {
    let table = || {
        let is_first = || sql!("'admin'::role < 'user'::role");
        define(notes)
            .check("is_role", sql!("note::role is not null"))
            .index(Index::on(notes.note).name("first").where_(is_first()))
    };
    assert_eq!(
        remove_a_label(table(), table()).await,
        around_the_enum(
            &[
                r#"ALTER TABLE "notes" DROP CONSTRAINT "is_role";"#,
                r#"DROP INDEX "first";"#,
            ],
            &[
                r#"CREATE INDEX "first" ON "notes" ("note") WHERE 'admin'::role < 'user'::role;"#,
                r#"ALTER TABLE "notes" ADD CONSTRAINT "is_role" CHECK (note::role is not null);"#,
            ]
        )
    );
}

#[tokio::test]
async fn a_generated_column_is_added_again() {
    #[derive(Table)]
    #[table(name = "notes", ident = notes_with_first)]
    struct NoteWithFirst {
        note: String,
        #[column(generated = sql!("'admin'::role < 'user'::role"))]
        is_first: bool,
    }
    assert_eq!(
        remove_a_label(notes_with_first, notes_with_first).await,
        around_the_enum(
            &[r#"ALTER TABLE "notes" DROP COLUMN "is_first";"#],
            &[
                r#"ALTER TABLE "notes" ADD COLUMN "is_first" boolean GENERATED ALWAYS AS ('admin'::role < 'user'::role) STORED NOT NULL;"#
            ]
        )
    );
}

#[derive(Table)]
#[table(name = "notes", ident = notes_with_default)]
struct NoteWithDefault {
    #[column(default = sql!("('admin'::role)::text"))]
    note: String,
}

const DROP_DEFAULT: &str = r#"ALTER TABLE "notes" ALTER COLUMN "note" DROP DEFAULT;"#;

#[tokio::test]
async fn a_default_is_set_again() {
    assert_eq!(
        remove_a_label(notes_with_default, notes_with_default).await,
        around_the_enum(
            &[DROP_DEFAULT],
            &[r#"ALTER TABLE "notes" ALTER COLUMN "note" SET DEFAULT ('admin'::role)::text;"#]
        )
    );
}

// The column is dropped before the enum, so its default is not dropped once more.
#[tokio::test]
async fn a_column_with_such_a_default_can_become_generated() {
    #[derive(Table)]
    #[table(name = "notes", ident = generated_notes)]
    struct GeneratedNote {
        #[column(generated = sql!("'new'"))]
        note: String,
    }
    assert_eq!(
        remove_a_label(notes_with_default, generated_notes).await,
        around_the_enum(
            &[r#"ALTER TABLE "notes" DROP COLUMN "note";"#],
            &[
                r#"ALTER TABLE "notes" ADD COLUMN "note" text GENERATED ALWAYS AS ('new') STORED NOT NULL;"#
            ]
        )
    );
}

// The default is dropped once, and a new one is set once, after the new type.
#[tokio::test]
async fn a_default_can_change_or_go_in_the_same_migration() {
    #[derive(Table)]
    #[table(name = "notes", ident = notes_with_user)]
    struct NoteWithUser {
        #[column(default = sql!("('user'::role)::text"))]
        note: String,
    }
    #[derive(Table)]
    #[table(name = "notes", ident = short_notes)]
    struct ShortNote {
        #[column(sql_type = "varchar(10)", default = sql!("('user'::role)::text"))]
        note: String,
    }
    const SET_USER: &str =
        r#"ALTER TABLE "notes" ALTER COLUMN "note" SET DEFAULT ('user'::role)::text;"#;

    assert_eq!(
        remove_a_label(notes_with_default, notes).await,
        around_the_enum(&[DROP_DEFAULT], &[])
    );
    assert_eq!(
        remove_a_label(notes_with_default, notes_with_user).await,
        around_the_enum(&[DROP_DEFAULT], &[SET_USER])
    );
    assert_eq!(
        remove_a_label(notes_with_default, short_notes).await,
        around_the_enum(
            &[DROP_DEFAULT],
            &[
                r#"ALTER TABLE "notes" ALTER COLUMN "note" SET DATA TYPE varchar(10) USING "note"::varchar(10);"#,
                SET_USER,
            ]
        )
    );
}

#[tokio::test]
async fn columns_and_tables_with_such_sql_come_and_go_around_the_enum() {
    #[derive(Table)]
    #[table(name = "notes", ident = notes_with_removed_column)]
    struct NoteWithRemovedColumn {
        note: String,
        #[column(default = sql!("('admin'::role)::text"))]
        removed: String,
    }
    #[derive(Table)]
    #[table(name = "drafts")]
    struct Draft {
        #[column(default = sql!("('admin'::role)::text"))]
        text: String,
    }
    let from = Schema::new()
        .table(old_members)
        .table(notes_with_removed_column);
    let to = Schema::new().table(members).table(notes).table(drafts);

    assert_eq!(
        migrate(&from, &to).await,
        around_the_enum(
            &[r#"ALTER TABLE "notes" DROP COLUMN "removed";"#],
            &[
                "CREATE TABLE \"drafts\" (\n\t\"text\" text DEFAULT ('admin'::role)::text NOT NULL\n);\n"
            ]
        )
    );
}

#[tokio::test]
async fn an_enum_of_another_postgres_schema_is_found() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "crm", name = "role")]
    enum OldCrmRole {
        Admin,
        Guest,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "crm", name = "role")]
    enum CrmRole {
        Admin,
    }
    #[derive(Table)]
    #[table(name = "members", ident = members_before)]
    struct MemberBefore {
        kind: OldCrmRole,
    }
    #[derive(Table)]
    #[table(name = "members", ident = members_after)]
    struct MemberAfter {
        kind: CrmRole,
    }
    let checked = || {
        define(notes)
            .check("plain", sql!("note::crm.role is not null"))
            .check("quoted", sql!("note::\"crm\".\"role\" is not null"))
            .check("quoted_name", sql!("note::crm.\"role\" is not null"))
            .check("quoted_schema", sql!("note::\"crm\".role is not null"))
    };
    let from = Schema::new().table(members_before).table(checked());
    let to = Schema::new().table(members_after).table(checked());
    assert_eq!(
        migrate(&from, &to).await,
        [
            r#"ALTER TABLE "notes" DROP CONSTRAINT "plain";"#,
            r#"ALTER TABLE "notes" DROP CONSTRAINT "quoted";"#,
            r#"ALTER TABLE "notes" DROP CONSTRAINT "quoted_name";"#,
            r#"ALTER TABLE "notes" DROP CONSTRAINT "quoted_schema";"#,
            r#"ALTER TABLE "members" ALTER COLUMN "kind" SET DATA TYPE text;"#,
            r#"DROP TYPE "crm"."role";"#,
            r#"CREATE TYPE "crm"."role" AS ENUM('admin');"#,
            r#"ALTER TABLE "members" ALTER COLUMN "kind" SET DATA TYPE "crm"."role" USING "kind"::"crm"."role";"#,
            r#"ALTER TABLE "notes" ADD CONSTRAINT "plain" CHECK (note::crm.role is not null);"#,
            r#"ALTER TABLE "notes" ADD CONSTRAINT "quoted" CHECK (note::"crm"."role" is not null);"#,
            r#"ALTER TABLE "notes" ADD CONSTRAINT "quoted_name" CHECK (note::crm."role" is not null);"#,
            r#"ALTER TABLE "notes" ADD CONSTRAINT "quoted_schema" CHECK (note::"crm".role is not null);"#,
        ]
    );
}

// The check still has the old name of the enum when the migration begins.
#[tokio::test]
async fn sql_with_the_old_name_of_the_enum_is_found() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "user_role")]
    enum UserRole {
        Admin,
        User,
    }
    #[derive(Table)]
    #[table(name = "members", ident = members_with_user_role)]
    struct MemberWithUserRole {
        kind: UserRole,
    }
    let from = Schema::new()
        .table(old_members)
        .table(define(notes).check("is_role", sql!("note::role is not null")));
    let to = Schema::new()
        .table(members_with_user_role)
        .table(define(notes).check("is_role", sql!("note::user_role is not null")));

    let rename = [Rename::enum_("public.role", "user_role")];
    assert_eq!(
        migrate_with_renames(&from, &to, &rename).await,
        [
            r#"ALTER TYPE "role" RENAME TO "user_role";"#,
            r#"ALTER TABLE "notes" DROP CONSTRAINT "is_role";"#,
            r#"ALTER TABLE "members" ALTER COLUMN "kind" SET DATA TYPE text;"#,
            r#"DROP TYPE "user_role";"#,
            r#"CREATE TYPE "user_role" AS ENUM('admin', 'user');"#,
            r#"ALTER TABLE "members" ALTER COLUMN "kind" SET DATA TYPE "user_role" USING "kind"::"user_role";"#,
            r#"ALTER TABLE "notes" ADD CONSTRAINT "is_role" CHECK (note::user_role is not null);"#,
        ]
    );
}

// The check still has the old name of the Postgres schema when the migration begins.
#[tokio::test]
async fn sql_with_the_old_name_of_the_postgres_schema_is_found() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "crm", name = "role")]
    enum CrmRole {
        Admin,
        Guest,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "sales", name = "role")]
    enum SalesRole {
        Admin,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(schema = "sales", name = "user_role")]
    enum SalesUserRole {
        Admin,
    }
    #[derive(Table)]
    #[table(name = "members", ident = crm_members)]
    struct CrmMember {
        kind: CrmRole,
    }
    #[derive(Table)]
    #[table(name = "members", ident = sales_members)]
    struct SalesMember {
        kind: SalesRole,
    }
    #[derive(Table)]
    #[table(name = "members", ident = sales_members_with_user_role)]
    struct SalesMemberWithUserRole {
        kind: SalesUserRole,
    }
    let from = Schema::new()
        .table(crm_members)
        .table(define(notes).check("is_role", sql!("note::crm.role is not null")));

    let to = Schema::new()
        .table(sales_members)
        .table(define(notes).check("is_role", sql!("note::sales.role is not null")));
    let renames = [Rename::schema("crm", "sales")];
    assert_eq!(
        migrate_with_renames(&from, &to, &renames).await,
        [
            r#"ALTER SCHEMA "crm" RENAME TO "sales";
"#,
            r#"ALTER TABLE "notes" DROP CONSTRAINT "is_role";"#,
            r#"ALTER TABLE "members" ALTER COLUMN "kind" SET DATA TYPE text;"#,
            r#"DROP TYPE "sales"."role";"#,
            r#"CREATE TYPE "sales"."role" AS ENUM('admin');"#,
            r#"ALTER TABLE "members" ALTER COLUMN "kind" SET DATA TYPE "sales"."role" USING "kind"::"sales"."role";"#,
            r#"ALTER TABLE "notes" ADD CONSTRAINT "is_role" CHECK (note::sales.role is not null);"#,
        ]
    );

    // The enum gets a new name too.
    let to = Schema::new()
        .table(sales_members_with_user_role)
        .table(define(notes).check("is_role", sql!("note::sales.user_role is not null")));
    let renames = [
        Rename::schema("crm", "sales"),
        Rename::enum_("sales.role", "user_role"),
    ];
    let statements = migrate_with_renames(&from, &to, &renames).await;
    assert!(statements.contains(&r#"ALTER TABLE "notes" DROP CONSTRAINT "is_role";"#.to_owned()));
}

// A column often has the name of its enum. A view that is created again loses its grants.
#[tokio::test]
async fn sql_with_the_name_of_the_enum_that_does_not_cast_to_it_stays() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "role_of_guests")]
    enum OtherRole {
        Admin,
    }
    #[derive(Table)]
    #[table(name = "guests")]
    struct Guest {
        role: String,
        #[column(default = "role")]
        note: String,
        other: OtherRole,
    }
    let tables = |schema: Schema| {
        let checks = define(guests)
            .check("known", sql!("role <> '::role'"))
            .check("other", sql!("note::role_of_guests is not null"));
        let query =
            sql!("select role::text <> '' as is_first from (select note as role from guests) t");
        schema.table(checks).view(View::new(first_roles, query))
    };
    let from = tables(Schema::new().table(old_members));
    let to = tables(Schema::new().table(members));
    assert_eq!(migrate(&from, &to).await, REPLACE);
}
