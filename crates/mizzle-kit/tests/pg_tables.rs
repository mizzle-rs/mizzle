//! Creating and removing tables, ported from Drizzle's
//! `drizzle-kit/tests/postgres/pg-tables.test.ts`. The cases that rename or move a
//! table are in `pg_tables_renamed.rs`.

mod migration;

use jiff::civil::DateTime;
use migration::{create, migrate};
use mizzle::prelude::*;
use mizzle::{Index, References, Schema, UniqueConstraint, define};
use uuid::Uuid;

// drizzle-kit/tests/postgres/pg-tables.test.ts:57
#[tokio::test]
async fn add_table_1() {
    #[derive(Table)]
    #[table(name = "users")]
    struct User {}

    assert_eq!(
        create(&Schema::new().table(users)).await,
        ["CREATE TABLE \"users\" (\n\n);\n"]
    );
}

#[derive(Table)]
#[table(name = "users", ident = serial_users)]
struct SerialUser {
    #[column(primary_key, sql_type = "serial")]
    id: i32,
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:76
#[tokio::test]
async fn add_table_2() {
    assert_eq!(
        create(&Schema::new().table(serial_users)).await,
        ["CREATE TABLE \"users\" (\n\t\"id\" serial PRIMARY KEY\n);\n"]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:97
#[tokio::test]
async fn add_table_3() {
    let schema = Schema::new().table(define(serial_users).primary_key_name("users_pk"));

    assert_eq!(
        create(&schema).await,
        [concat!(
            "CREATE TABLE \"users\" (\n",
            "\t\"id\" serial,\n",
            "\tCONSTRAINT \"users_pk\" PRIMARY KEY(\"id\")\n",
            ");\n",
        )]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:121
#[tokio::test]
async fn add_table_4() {
    #[derive(Table)]
    #[table(name = "users")]
    struct User {
        id: Option<i32>,
    }
    #[derive(Table)]
    #[table(name = "posts")]
    struct Post {
        id: Option<i32>,
    }

    assert_eq!(
        create(&Schema::new().table(users).table(posts)).await,
        [
            "CREATE TABLE \"users\" (\n\t\"id\" integer\n);\n",
            "CREATE TABLE \"posts\" (\n\t\"id\" integer\n);\n",
        ]
    );
}

#[derive(Table)]
#[table(schema = "folder", name = "users", ident = folder_users)]
struct FolderUser {
    id: Option<i32>,
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:142. A schema is known through its
// tables, so here it has one before the migration.
#[tokio::test]
async fn add_table_5() {
    #[derive(Table)]
    #[table(schema = "folder", name = "posts")]
    struct Post {
        id: i32,
    }

    let from = Schema::new().table(posts);
    let to = Schema::new().table(posts).table(folder_users);
    assert_eq!(
        migrate(&from, &to).await,
        ["CREATE TABLE \"folder\".\"users\" (\n\t\"id\" integer\n);\n"]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:170. `generate` asks whether it is a rename.
#[tokio::test]
async fn add_table_6() {
    #[derive(Table)]
    #[table(name = "users1")]
    struct Before {
        id: Option<i32>,
    }
    #[derive(Table)]
    #[table(name = "users2")]
    struct After {
        id: Option<i32>,
    }

    assert_eq!(
        migrate(&Schema::new().table(users1), &Schema::new().table(users2)).await,
        [
            "CREATE TABLE \"users2\" (\n\t\"id\" integer\n);\n",
            "DROP TABLE \"users1\";",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:525 and :551
#[tokio::test]
async fn add_schema_and_table() {
    assert_eq!(
        create(&Schema::new().table(folder_users)).await,
        [
            "CREATE SCHEMA \"folder\";\n",
            "CREATE TABLE \"folder\".\"users\" (\n\t\"id\" integer\n);\n",
        ]
    );
}

#[derive(Table)]
#[table(name = "users", ident = named_users)]
struct NamedUser {
    name: Option<String>,
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:244
#[tokio::test]
async fn add_table_9() {
    let schema = Schema::new().table(define(named_users).unique(named_users.name));

    assert_eq!(
        create(&schema).await,
        ["CREATE TABLE \"users\" (\n\t\"name\" text UNIQUE\n);\n"]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:268
#[tokio::test]
async fn add_table_10() {
    let unique = UniqueConstraint::on(named_users.name).name("name_unique");
    let schema = Schema::new().table(define(named_users).unique(unique));

    assert_eq!(
        create(&schema).await,
        ["CREATE TABLE \"users\" (\n\t\"name\" text CONSTRAINT \"name_unique\" UNIQUE\n);\n"]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:291 and :382, which are one form
// here.
#[tokio::test]
async fn add_table_11_and_15() {
    let unique = UniqueConstraint::on(named_users.name)
        .name("name_unique")
        .nulls_not_distinct();
    let schema = Schema::new().table(define(named_users).unique(unique));

    assert_eq!(
        create(&schema).await,
        [
            "CREATE TABLE \"users\" (\n\t\"name\" text CONSTRAINT \"name_unique\" UNIQUE NULLS NOT DISTINCT\n);\n"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:314 and :359, which are one form
// here.
#[tokio::test]
async fn add_table_12_and_14() {
    let unique = UniqueConstraint::on(named_users.name)
        .name("users_name_key")
        .nulls_not_distinct();
    let schema = Schema::new().table(define(named_users).unique(unique));

    assert_eq!(
        create(&schema).await,
        [
            "CREATE TABLE \"users\" (\n\t\"name\" text CONSTRAINT \"users_name_key\" UNIQUE NULLS NOT DISTINCT\n);\n"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:337
#[tokio::test]
async fn add_table_13() {
    let unique = UniqueConstraint::on(named_users.name).name("users_name_key");
    let schema = Schema::new().table(define(named_users).unique(unique));

    assert_eq!(
        create(&schema).await,
        ["CREATE TABLE \"users\" (\n\t\"name\" text CONSTRAINT \"users_name_key\" UNIQUE\n);\n"]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:402. Drizzle also lists an alias of
// the table and has to skip it. Here an alias does not compile in a `Schema`.
#[tokio::test]
async fn add_table_16() {
    let index = Index::on(named_users.name).name("name_idx");
    let schema = Schema::new().table(define(named_users).index(index));

    assert_eq!(
        create(&schema).await,
        [
            "CREATE TABLE \"users\" (\n\t\"name\" text\n);\n",
            "CREATE INDEX \"name_idx\" ON \"users\" (\"name\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:423
#[tokio::test]
async fn multiproject_schema_add_table_1() {
    #[derive(Table)]
    #[table(name = "prefix_users")]
    struct User {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
    }

    assert_eq!(
        create(&Schema::new().table(prefix_users)).await,
        ["CREATE TABLE \"prefix_users\" (\n\t\"id\" serial PRIMARY KEY\n);\n"]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:922
#[tokio::test]
async fn create_table_with_tsvector() {
    #[derive(Table)]
    #[table(name = "posts")]
    struct Post {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        title: String,
        description: String,
    }

    let search = Index::on(sql!(String, "to_tsvector('english', {})", posts.title))
        .name("title_search_index")
        .using("gin");
    let schema = Schema::new().table(define(posts).index(search));

    assert_eq!(
        create(&schema).await,
        [
            "CREATE TABLE \"posts\" (\n\t\"id\" serial PRIMARY KEY,\n\t\"title\" text NOT NULL,\n\t\"description\" text NOT NULL\n);\n",
            "CREATE INDEX \"title_search_index\" ON \"posts\" USING gin (to_tsvector('english', \"title\"));",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:949
#[tokio::test]
async fn composite_primary_key() {
    #[derive(Table)]
    #[table(name = "works_to_creators")]
    struct WorkToCreator {
        #[column(primary_key)]
        work_id: i32,
        #[column(primary_key)]
        creator_id: i32,
        #[column(primary_key)]
        classification: String,
    }

    assert_eq!(
        create(&Schema::new().table(works_to_creators)).await,
        [
            "CREATE TABLE \"works_to_creators\" (\n\t\"work_id\" integer,\n\t\"creator_id\" integer,\n\t\"classification\" text,\n\tCONSTRAINT \"works_to_creators_pkey\" PRIMARY KEY(\"work_id\",\"creator_id\",\"classification\")\n);\n"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:975
#[tokio::test]
async fn add_column_before_creating_unique_constraint() {
    #[derive(Table)]
    #[table(name = "table", ident = before)]
    struct Before {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
    }
    #[derive(Table)]
    #[table(name = "table", ident = after)]
    struct After {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        name: String,
    }

    let unique = UniqueConstraint::on(after.name).name("uq");
    let to = Schema::new().table(define(after).unique(unique));
    assert_eq!(
        migrate(&Schema::new().table(before), &to).await,
        [
            "ALTER TABLE \"table\" ADD COLUMN \"name\" text NOT NULL;",
            "ALTER TABLE \"table\" ADD CONSTRAINT \"uq\" UNIQUE(\"name\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:1046. Drizzle's `gin_trgm_ops` needs
// an extension, so this has an operator class of Postgres itself. The index has a
// name, because an operator class makes its key an expression.
#[tokio::test]
async fn add_index_with_op() {
    #[derive(Table)]
    #[table(name = "users")]
    struct User {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        name: String,
    }

    let index = Index::on(sql!(String, "{} text_pattern_ops", users.name)).name("users_name_index");
    let to = Schema::new().table(define(users).index(index));
    assert_eq!(
        migrate(&Schema::new().table(users), &to).await,
        ["CREATE INDEX \"users_name_index\" ON \"users\" (\"name\" text_pattern_ops);"]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:1073
#[tokio::test]
async fn optional_db_aliases_snake_case() {
    #[derive(Table)]
    #[table(name = "t1")]
    struct T1 {
        #[column(primary_key)]
        t1_id1: i32,
        t1_col2: i32,
        t1_col3: i32,
        t2_ref: i32,
        t1_uni: i32,
        t1_uni_idx: i32,
        t1_idx: i32,
        t1_uni1: Option<i32>,
    }
    #[derive(Table)]
    #[table(name = "t2")]
    struct T2 {
        #[column(primary_key, sql_type = "serial")]
        t2_id: i32,
    }
    #[derive(Table)]
    #[table(name = "t3")]
    struct T3 {
        #[column(primary_key)]
        t3_id1: i32,
        #[column(primary_key)]
        t3_id2: i32,
    }

    let t1_definition = define(t1)
        .unique(t1.t1_uni1)
        .unique(UniqueConstraint::on(t1.t1_uni).name("t1_uni"))
        .index(Index::on(t1.t1_uni_idx).name("t1_uni_idx").unique())
        .index(
            Index::on(t1.t1_idx)
                .name("t1_idx")
                .where_(sql!("{} > 0", t1.t1_idx)),
        )
        .foreign_key(t1.t2_ref, t2.t2_id)
        .foreign_key((t1.t1_col2, t1.t1_col3), (t3.t3_id1, t3.t3_id2));
    let schema = Schema::new().table(t1_definition).table(t2).table(t3);

    assert_eq!(
        create(&schema).await,
        [
            r#"CREATE TABLE "t1" (
	"t1_id1" integer PRIMARY KEY,
	"t1_col2" integer NOT NULL,
	"t1_col3" integer NOT NULL,
	"t2_ref" integer NOT NULL,
	"t1_uni" integer NOT NULL CONSTRAINT "t1_uni" UNIQUE,
	"t1_uni_idx" integer NOT NULL,
	"t1_idx" integer NOT NULL,
	"t1_uni1" integer UNIQUE
);
"#,
            r#"CREATE TABLE "t2" (
	"t2_id" serial PRIMARY KEY
);
"#,
            r#"CREATE TABLE "t3" (
	"t3_id1" integer,
	"t3_id2" integer,
	CONSTRAINT "t3_pkey" PRIMARY KEY("t3_id1","t3_id2")
);
"#,
            r#"CREATE UNIQUE INDEX "t1_uni_idx" ON "t1" ("t1_uni_idx");"#,
            r#"CREATE INDEX "t1_idx" ON "t1" ("t1_idx") WHERE "t1_idx" > 0;"#,
            r#"ALTER TABLE "t1" ADD CONSTRAINT "t1_t2_ref_t2_t2_id_fkey" FOREIGN KEY ("t2_ref") REFERENCES "t2"("t2_id");"#,
            r#"ALTER TABLE "t1" ADD CONSTRAINT "t1_t1_col2_t1_col3_t3_t3_id1_t3_id2_fkey" FOREIGN KEY ("t1_col2","t1_col3") REFERENCES "t3"("t3_id1","t3_id2");"#,
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:1167
#[tokio::test]
async fn create_table_camel_case_to_snake_case() {
    #[derive(Table)]
    #[table(name = "table_snake_case1")]
    struct SnakeCase {
        #[column(primary_key)]
        column_camel_case1: i32,
        #[column(primary_key)]
        column_camel_case2: i32,
        column_camel_case3: Option<i32>,
    }

    let table = table_snake_case1;
    let definition = define(table)
        .unique((table.column_camel_case1, table.column_camel_case3))
        .index(Index::on((table.column_camel_case2, table.column_camel_case3)).unique());

    assert_eq!(
        create(&Schema::new().table(definition)).await,
        [
            concat!(
                "CREATE TABLE \"table_snake_case1\" (\n",
                "\t\"column_camel_case1\" integer,\n",
                "\t\"column_camel_case2\" integer,\n",
                "\t\"column_camel_case3\" integer,\n",
                "\tCONSTRAINT \"table_snake_case1_pkey\" PRIMARY KEY(\"column_camel_case1\",\"column_camel_case2\"),\n",
                "\tCONSTRAINT \"table_snake_case1_column_camel_case1_column_camel_case3_unique\" UNIQUE(\"column_camel_case1\",\"column_camel_case3\")\n",
                ");\n",
            ),
            "CREATE UNIQUE INDEX \"table_snake_case1_column_camel_case2_column_camel_case3_index\" ON \"table_snake_case1\" (\"column_camel_case2\",\"column_camel_case3\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:1586
#[tokio::test]
async fn issue_5761() {
    #[derive(Table)]
    #[table(name = "widgets", ident = without_schema)]
    struct WithoutSchema {
        #[column(primary_key, default = sql!("gen_random_uuid()"))]
        id: Uuid,
        deleted_at: Option<DateTime>,
    }
    #[derive(Table)]
    #[table(schema = "public", name = "widgets", ident = in_public)]
    struct InPublic {
        #[column(primary_key, default = sql!("gen_random_uuid()"))]
        id: Uuid,
        deleted_at: Option<DateTime>,
    }

    let from = define(without_schema).index(
        Index::on(without_schema.id)
            .name("idx_widgets_active")
            .unique()
            .where_(sql!("{} IS NULL", without_schema.deleted_at)),
    );
    let to = define(in_public).index(
        Index::on(in_public.id)
            .name("idx_widgets_active")
            .unique()
            .where_(sql!("{} IS NULL", in_public.deleted_at)),
    );

    assert_eq!(
        migrate(&Schema::new().table(from), &Schema::new().table(to)).await,
        Vec::<String>::new()
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:1626
#[tokio::test]
async fn issue_4790() {
    #[derive(Table)]
    #[table(name = "fields")]
    struct Field {
        #[column(primary_key, sql_type = "varchar")]
        id: String,
        #[column(sql_type = "varchar")]
        table_id: Option<String>,
        #[column(default = Some(false))]
        is_primary: Option<bool>,
    }

    let index = Index::on(fields.table_id)
        .name("idx_one_primary_per_table")
        .unique()
        .where_(eq(fields.is_primary, Some(true)));

    assert_eq!(
        create(&Schema::new().table(define(fields).index(index))).await,
        [
            "CREATE TABLE \"fields\" (\n\t\"id\" varchar PRIMARY KEY,\n\t\"table_id\" varchar,\n\t\"is_primary\" boolean DEFAULT false\n);\n",
            "CREATE UNIQUE INDEX \"idx_one_primary_per_table\" ON \"fields\" (\"table_id\") WHERE \"is_primary\" = true;",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:1660. Drizzle checks that the second
// push is empty, as `migrate` does.
#[tokio::test]
async fn issue_6256_composite_foreign_key_expression_index_and_empty_array_default() {
    #[derive(Table)]
    #[table(name = "parent")]
    struct Parent {
        #[column(primary_key)]
        id: String,
        project_id: String,
    }
    #[derive(Table)]
    #[table(name = "child")]
    struct Child {
        #[column(primary_key)]
        id: String,
        project_id: String,
        thread_id: Option<String>,
        actor_id: String,
        scope: String,
        revoked_at: Option<DateTime>,
        member_type: String,
        #[column(default = vec![])]
        tags: Vec<String>,
    }

    let parent_definition = define(parent)
        .unique(UniqueConstraint::on((parent.id, parent.project_id)).name("parent_id_project_uq"));
    let child_definition = define(child)
        .foreign_key(
            (child.thread_id, child.project_id),
            References::to((parent.id, parent.project_id)).name("child_thread_project_fk"),
        )
        .index(
            Index::on((
                child.project_id,
                child.actor_id,
                child.scope,
                sql!(String, "coalesce({}, '')", child.thread_id),
            ))
            .name("child_live_actor_idx")
            .unique()
            .where_(sql!(
                "{} IS NULL AND {} = 'agent'",
                child.revoked_at,
                child.member_type
            )),
        );
    let schema = Schema::new()
        .table(parent_definition)
        .table(child_definition);

    assert_eq!(create(&schema).await.len(), 4);
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:446
#[tokio::test]
async fn multiproject_schema_drop_table_1() {
    #[derive(Table)]
    #[table(name = "prefix_users")]
    struct User {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
    }

    assert_eq!(
        migrate(&Schema::new().table(prefix_users), &Schema::new()).await,
        ["DROP TABLE \"prefix_users\";"]
    );
}

#[derive(Table)]
#[table(name = "table1")]
struct Referenced {
    #[column(primary_key)]
    column1: i32,
}

#[derive(Table)]
#[table(name = "table2")]
struct Referencing {
    #[column(primary_key)]
    column1: i32,
    column2: Option<i32>,
}

fn tables_with_a_foreign_key() -> Schema {
    Schema::new()
        .table(table1)
        .table(define(table2).foreign_key(table2.column2, table1.column1))
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:851
#[tokio::test]
async fn drop_tables_with_fk_constraint_1() {
    assert_eq!(
        migrate(&tables_with_a_foreign_key(), &Schema::new()).await,
        [
            "ALTER TABLE \"table2\" DROP CONSTRAINT \"table2_column2_table1_column1_fkey\";",
            "DROP TABLE \"table1\";",
            "DROP TABLE \"table2\";",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:884 and pg-constraints.test.ts:2195
#[tokio::test]
async fn drop_tables_with_fk_constraint_2() {
    assert_eq!(
        migrate(&tables_with_a_foreign_key(), &Schema::new().table(table2)).await,
        [
            "ALTER TABLE \"table2\" DROP CONSTRAINT \"table2_column2_table1_column1_fkey\";",
            "DROP TABLE \"table1\";",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:1004
#[tokio::test]
async fn alter_composite_primary_key() {
    #[derive(Table)]
    #[table(name = "table", ident = before)]
    struct Before {
        #[column(primary_key)]
        col1: i32,
        #[column(primary_key)]
        col2: i32,
        col3: String,
    }
    #[derive(Table)]
    #[table(name = "table", ident = after)]
    struct After {
        col1: i32,
        #[column(primary_key)]
        col2: i32,
        #[column(primary_key)]
        col3: String,
    }

    assert_eq!(
        migrate(
            &Schema::new().table(define(before).primary_key_name("table_pk")),
            &Schema::new().table(define(after).primary_key_name("table_pk"))
        )
        .await,
        [
            "ALTER TABLE \"table\" DROP CONSTRAINT \"table_pk\";",
            "ALTER TABLE \"table\" ADD CONSTRAINT \"table_pk\" PRIMARY KEY(\"col2\",\"col3\");",
        ]
    );
}
