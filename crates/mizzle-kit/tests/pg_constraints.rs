//! Creating, changing and removing primary keys, foreign keys, unique constraints and
//! checks, ported from Drizzle's `drizzle-kit/tests/postgres/pg-constraints.test.ts`.

mod migration;

use jiff::Timestamp;
use migration::{create, migrate};
use mizzle::prelude::*;
use mizzle::{Index, References, ReferentialAction, Schema, UniqueConstraint, define};
use uuid::Uuid;

#[derive(Table)]
#[table(name = "users")]
struct User {
    name: Option<String>,
}

#[derive(Table)]
#[table(name = "users", ident = keyed_users)]
struct KeyedUser {
    #[column(primary_key)]
    name: String,
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:42
#[tokio::test]
async fn unique_1() {
    let to = Schema::new().table(define(users).unique(users.name));
    assert_eq!(
        migrate(&Schema::new().table(users), &to).await,
        ["ALTER TABLE \"users\" ADD CONSTRAINT \"users_name_key\" UNIQUE(\"name\");"]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:69, :96 and :177, which are one
// form here
#[tokio::test]
async fn unique_2_3_and_6() {
    let unique = UniqueConstraint::on(users.name).name("unique_name");
    let to = Schema::new().table(define(users).unique(unique));
    assert_eq!(
        migrate(&Schema::new().table(users), &to).await,
        ["ALTER TABLE \"users\" ADD CONSTRAINT \"unique_name\" UNIQUE(\"name\");"]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:123, :150 and :204, which are
// one form here
#[tokio::test]
async fn unique_4_5_and_7() {
    let unique = UniqueConstraint::on(users.name)
        .name("unique_name")
        .nulls_not_distinct();
    let to = Schema::new().table(define(users).unique(unique));
    assert_eq!(
        migrate(&Schema::new().table(users), &to).await,
        [
            "ALTER TABLE \"users\" ADD CONSTRAINT \"unique_name\" UNIQUE NULLS NOT DISTINCT(\"name\");"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1037
#[tokio::test]
async fn pk_1() {
    assert_eq!(
        migrate(
            &Schema::new().table(users),
            &Schema::new().table(keyed_users)
        )
        .await,
        ["ALTER TABLE \"users\" ADD PRIMARY KEY (\"name\");"]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1059, :1080 and :1100, which
// are one form here
#[tokio::test]
async fn pk_2_3_and_4() {
    let schema = Schema::new().table(keyed_users);
    assert_eq!(migrate(&schema, &schema).await, Vec::<String>::new());
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1680
#[tokio::test]
async fn add_column_with_pk_to_table_where_was_no_pk() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        id: Option<i64>,
    }
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        id: Option<i64>,
        #[column(primary_key)]
        age: i64,
    }

    assert_eq!(
        migrate(&Schema::new().table(before), &Schema::new().table(after)).await,
        [
            "ALTER TABLE \"users\" ADD COLUMN \"age\" bigint;",
            "ALTER TABLE \"users\" ADD PRIMARY KEY (\"age\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1813
#[tokio::test]
async fn fk_1() {
    #[derive(Table)]
    #[table(name = "posts")]
    struct Post {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        #[column(name = "authorId")]
        author_id: Option<i32>,
    }
    #[derive(Table)]
    #[table(name = "users", ident = authors)]
    struct Author {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
    }

    let schema = Schema::new()
        .table(define(posts).foreign_key(posts.author_id, authors.id))
        .table(authors);
    assert_eq!(
        create(&schema).await,
        [
            "CREATE TABLE \"posts\" (\n\t\"id\" serial PRIMARY KEY,\n\t\"authorId\" integer\n);\n",
            "CREATE TABLE \"users\" (\n\t\"id\" serial PRIMARY KEY\n);\n",
            "ALTER TABLE \"posts\" ADD CONSTRAINT \"posts_authorId_users_id_fkey\" FOREIGN KEY (\"authorId\") REFERENCES \"users\"(\"id\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1840
#[tokio::test]
async fn fk_2() {
    #[derive(Table)]
    #[table(name = "123456789_123456789_users", ident = table)]
    struct Row {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        id2: Option<i32>,
    }

    let schema = Schema::new().table(define(table).foreign_key(table.id2, table.id));
    assert_eq!(
        create(&schema).await,
        [
            "CREATE TABLE \"123456789_123456789_users\" (\n\t\"id\" serial PRIMARY KEY,\n\t\"id2\" integer\n);\n",
            "ALTER TABLE \"123456789_123456789_users\" ADD CONSTRAINT \"123456789_123456789_users_id2_123456789_123456789_users_id_fkey\" FOREIGN KEY (\"id2\") REFERENCES \"123456789_123456789_users\"(\"id\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1860
#[tokio::test]
async fn fk_3() {
    #[derive(Table)]
    #[table(name = "1234567890_1234567890_users", ident = table)]
    struct Row {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        id2: Option<i32>,
    }

    let schema = Schema::new().table(define(table).foreign_key(table.id2, table.id));
    assert_eq!(
        create(&schema).await,
        [
            "CREATE TABLE \"1234567890_1234567890_users\" (\n\t\"id\" serial PRIMARY KEY,\n\t\"id2\" integer\n);\n",
            "ALTER TABLE \"1234567890_1234567890_users\" ADD CONSTRAINT \"1234567890_1234567890_users_2Ge3281eRCJ5_fkey\" FOREIGN KEY (\"id2\") REFERENCES \"1234567890_1234567890_users\"(\"id\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1880
#[tokio::test]
async fn fk_4() {
    #[derive(Table)]
    #[table(name = "1234567890_1234567890_1234567890_123456_users", ident = table)]
    struct Row {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        id2: Option<i32>,
    }

    let schema = Schema::new().table(define(table).foreign_key(table.id2, table.id));
    assert_eq!(
        create(&schema).await,
        [
            "CREATE TABLE \"1234567890_1234567890_1234567890_123456_users\" (\n\t\"id\" serial PRIMARY KEY,\n\t\"id2\" integer\n);\n",
            "ALTER TABLE \"1234567890_1234567890_1234567890_123456_users\" ADD CONSTRAINT \"ydU6odH887YL_fkey\" FOREIGN KEY (\"id2\") REFERENCES \"1234567890_1234567890_1234567890_123456_users\"(\"id\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1899
#[tokio::test]
async fn fk_5() {
    #[derive(Table)]
    #[table(name = "users", ident = table)]
    struct Row {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        id2: Option<i32>,
    }

    let schema = Schema::new().table(define(table).foreign_key(table.id2, table.id));
    assert_eq!(
        create(&schema).await,
        [
            "CREATE TABLE \"users\" (\n\t\"id\" serial PRIMARY KEY,\n\t\"id2\" integer\n);\n",
            "ALTER TABLE \"users\" ADD CONSTRAINT \"users_id2_users_id_fkey\" FOREIGN KEY (\"id2\") REFERENCES \"users\"(\"id\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2243, which only checks that
// the SQL runs
#[tokio::test]
async fn constraints_order() {
    #[derive(Table)]
    #[table(name = "users", ident = referenced)]
    struct Referenced {
        col1: Option<String>,
        col2: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "posts")]
    struct Post {
        col1: Option<String>,
        col2: Option<String>,
    }

    let posts_definition =
        define(posts).foreign_key((posts.col1, posts.col2), (referenced.col1, referenced.col2));
    let schema = Schema::new()
        .table(posts_definition)
        .table(define(referenced).unique((referenced.col1, referenced.col2)));
    assert_eq!(create(&schema).await.len(), 3);
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2268. Constraints come in the
// order of the definition. Drizzle puts the unique constraints of the table before
// those of its columns, and the foreign keys after them.
#[tokio::test]
async fn constraints_order_2() {
    #[derive(Table)]
    #[table(name = "table1")]
    struct Table1 {
        col1: Option<String>,
        col2: Option<String>,
        col3: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "table2")]
    struct Table2 {
        col1: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "table3")]
    struct Table3 {
        col1: Option<String>,
        col2: Option<String>,
        col3: Option<String>,
        col4: Option<String>,
    }

    let from = Schema::new().table(table1).table(table2).table(table3);
    let to = Schema::new()
        .table(
            define(table1)
                .unique((table1.col2, table1.col3))
                .unique(table1.col1),
        )
        .table(define(table2).index(Index::on(table2.col1).unique()))
        .table(
            define(table3)
                .foreign_key(table3.col1, table1.col1)
                .foreign_key(table3.col4, table2.col1)
                .foreign_key((table3.col2, table3.col3), (table1.col2, table1.col3)),
        );
    assert_eq!(
        migrate(&from, &to).await,
        [
            "ALTER TABLE \"table1\" ADD CONSTRAINT \"table1_col2_col3_unique\" UNIQUE(\"col2\",\"col3\");",
            "ALTER TABLE \"table1\" ADD CONSTRAINT \"table1_col1_key\" UNIQUE(\"col1\");",
            "CREATE UNIQUE INDEX \"table2_col1_index\" ON \"table2\" (\"col1\");",
            "ALTER TABLE \"table3\" ADD CONSTRAINT \"table3_col1_table1_col1_fkey\" FOREIGN KEY (\"col1\") REFERENCES \"table1\"(\"col1\");",
            "ALTER TABLE \"table3\" ADD CONSTRAINT \"table3_col4_table2_col1_fkey\" FOREIGN KEY (\"col4\") REFERENCES \"table2\"(\"col1\");",
            "ALTER TABLE \"table3\" ADD CONSTRAINT \"table3_col2_col3_table1_col2_col3_fkey\" FOREIGN KEY (\"col2\",\"col3\") REFERENCES \"table1\"(\"col2\",\"col3\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2518
#[tokio::test]
async fn fk_name_is_too_long() {
    #[derive(Table)]
    #[table(name = "table1_loooooong", ident = table1)]
    struct Table1 {
        #[column(primary_key)]
        column1_looooong: i32,
    }
    #[derive(Table)]
    #[table(name = "table2_loooooong", ident = table2)]
    struct Table2 {
        column1_looooong: i32,
    }

    let schema = Schema::new()
        .table(table1)
        .table(define(table2).foreign_key(table2.column1_looooong, table1.column1_looooong));
    assert_eq!(
        create(&schema).await,
        [
            "CREATE TABLE \"table1_loooooong\" (\n\t\"column1_looooong\" integer PRIMARY KEY\n);\n",
            "CREATE TABLE \"table2_loooooong\" (\n\t\"column1_looooong\" integer NOT NULL\n);\n",
            "ALTER TABLE \"table2_loooooong\" ADD CONSTRAINT \"table2_loooooong_KObGFnvgHDVg_fkey\" FOREIGN KEY (\"column1_looooong\") REFERENCES \"table1_loooooong\"(\"column1_looooong\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2553
#[tokio::test]
async fn enums_in_check() {
    #[derive(Clone, IntoValue, FromValue)]
    enum Unit {
        Kg,
        Lb,
    }
    #[derive(Table)]
    #[table(name = "table")]
    struct Weight {
        unit: Option<Unit>,
    }

    let definition = define(table).check(
        "unit_valid",
        sql!("{} in ({}, {})", table.unit, Unit::Kg, Unit::Lb),
    );
    assert_eq!(
        create(&Schema::new().table(definition)).await,
        [
            "CREATE TABLE \"table\" (\n\t\"unit\" text,\n\tCONSTRAINT \"unit_valid\" CHECK (\"unit\" in ('kg', 'lb'))\n);\n"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2576 and :2596, which check that
// a second migration is empty
#[tokio::test]
async fn composite_pk_multistep_2_and_3() {
    #[derive(Table)]
    #[table(name = "userAsyncTask", ident = tasks)]
    struct Task {
        #[column(primary_key)]
        identifier: String,
        #[column(primary_key, name = "userId")]
        user_id: String,
        #[column(primary_key, name = "type")]
        kind: String,
    }

    let schema = Schema::new().table(tasks);
    assert_eq!(migrate(&schema, &schema).await, Vec::<String>::new());
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2618, which checks that a second
// migration is empty
#[tokio::test]
async fn not_null() {
    #[derive(Table)]
    #[table(name = "table1")]
    struct Table1 {
        #[column(primary_key)]
        col1: i32,
        col2: i32,
        col3: Option<i32>,
    }

    let definition =
        define(table1).check("table1_col3_not_null", sql!("{} IS NOT NULL", table1.col3));
    let schema = Schema::new().table(definition);
    assert_eq!(migrate(&schema, &schema).await, Vec::<String>::new());
}

#[derive(Table)]
#[table(name = "table")]
struct ThreeColumns {
    col1: Option<i32>,
    col2: Option<i32>,
    col3: Option<i32>,
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2640. Drizzle writes `desc` in
// lower case, because its `desc(..)` in an index is an expression.
#[tokio::test]
async fn issue_4704_composite_index_with_sort_outputs() {
    let index = Index::on((table.col1, table.col2, desc(table.col3))).name("table_composite_idx");
    assert_eq!(
        create(&Schema::new().table(define(table).index(index))).await,
        [
            "CREATE TABLE \"table\" (\n\t\"col1\" integer,\n\t\"col2\" integer,\n\t\"col3\" integer\n);\n",
            "CREATE INDEX \"table_composite_idx\" ON \"table\" (\"col1\",\"col2\",\"col3\" DESC);",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2698
#[tokio::test]
async fn issue_5879() {
    let unique = UniqueConstraint::on((table.col1, table.col2, table.col3))
        .name("prices_unique")
        .nulls_not_distinct();
    assert_eq!(
        create(&Schema::new().table(define(table).unique(unique))).await,
        [
            "CREATE TABLE \"table\" (\n\t\"col1\" integer,\n\t\"col2\" integer,\n\t\"col3\" integer,\n\tCONSTRAINT \"prices_unique\" UNIQUE NULLS NOT DISTINCT(\"col1\",\"col2\",\"col3\")\n);\n"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2728
#[tokio::test]
async fn issue_5955() {
    #[derive(Table)]
    #[table(name = "customer_category_assignment", ident = assignments)]
    struct Assignment {
        #[column(primary_key, default = sql!("gen_random_uuid()"))]
        id: Uuid,
        #[column(default = sql!("now()"))]
        created_at: Timestamp,
        customer_id: i32,
        category_id: i32,
    }

    let from = Schema::new().table(assignments);
    assert_eq!(
        create(&from).await,
        [
            "CREATE TABLE \"customer_category_assignment\" (\n\t\"id\" uuid PRIMARY KEY DEFAULT gen_random_uuid(),\n\t\"created_at\" timestamp with time zone DEFAULT now() NOT NULL,\n\t\"customer_id\" integer NOT NULL,\n\t\"category_id\" integer NOT NULL\n);\n"
        ]
    );

    let unique = UniqueConstraint::on((assignments.customer_id, assignments.category_id))
        .name("uq_customer_category_assignment");
    let to = Schema::new().table(define(assignments).unique(unique));
    assert_eq!(
        migrate(&from, &to).await,
        [
            "ALTER TABLE \"customer_category_assignment\" ADD CONSTRAINT \"uq_customer_category_assignment\" UNIQUE(\"customer_id\",\"category_id\");"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2776
#[tokio::test]
async fn issue_6193_order_in_composite_pks() {
    #[derive(Table)]
    #[table(name = "table", ident = usage)]
    struct Usage {
        #[column(primary_key)]
        service: String,
        #[column(primary_key)]
        day: String,
        #[column(default = 0)]
        count: i32,
        #[column(default = sql!("now()"))]
        updated_at: Timestamp,
    }

    assert_eq!(
        create(&Schema::new().table(usage)).await,
        [
            "CREATE TABLE \"table\" (\n\t\"service\" text,\n\t\"day\" text,\n\t\"count\" integer DEFAULT 0 NOT NULL,\n\t\"updated_at\" timestamp with time zone DEFAULT now() NOT NULL,\n\tCONSTRAINT \"table_pkey\" PRIMARY KEY(\"service\",\"day\")\n);\n"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2831
#[tokio::test]
async fn issue_6368() {
    #[derive(Table)]
    #[table(name = "chunk", ident = chunks)]
    struct Chunk {
        item_id: String,
        kind: String,
        text: String,
    }

    let index = Index::on((
        chunks.item_id,
        chunks.kind,
        sql!(String, "md5({})", chunks.text),
    ))
    .name("chunk_item_kind_md5_uniq")
    .unique();
    assert_eq!(
        create(&Schema::new().table(define(chunks).index(index))).await,
        [
            "CREATE TABLE \"chunk\" (\n\t\"item_id\" text NOT NULL,\n\t\"kind\" text NOT NULL,\n\t\"text\" text NOT NULL\n);\n",
            "CREATE UNIQUE INDEX \"chunk_item_kind_md5_uniq\" ON \"chunk\" (\"item_id\",\"kind\",md5(\"text\"));",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:231
#[tokio::test]
async fn unique_8() {
    let named = |name: &str| {
        Schema::new().table(define(users).unique(UniqueConstraint::on(users.name).name(name)))
    };
    assert_eq!(
        migrate(&named("unique_name"), &named("unique_name2")).await,
        [
            "ALTER TABLE \"users\" DROP CONSTRAINT \"unique_name\";",
            "ALTER TABLE \"users\" ADD CONSTRAINT \"unique_name2\" UNIQUE(\"name\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2666
#[tokio::test]
async fn issue_5585_alter_unique_constraint() {
    let unique = || UniqueConstraint::on(table.col1).name("table_unique");
    let from = Schema::new().table(define(table).unique(unique()));
    let to = Schema::new().table(define(table).unique(unique().nulls_not_distinct()));
    assert_eq!(
        migrate(&from, &to).await,
        [
            "ALTER TABLE \"table\" DROP CONSTRAINT \"table_unique\";",
            "ALTER TABLE \"table\" ADD CONSTRAINT \"table_unique\" UNIQUE NULLS NOT DISTINCT(\"col1\");",
        ]
    );
}

#[derive(Table)]
#[table(name = "Step", ident = steps)]
struct Step {
    #[column(primary_key)]
    id: i64,
}

#[derive(Table)]
#[table(name = "Branch", ident = branches)]
struct Branch {
    #[column(primary_key)]
    id: i64,
    #[column(name = "stepId")]
    step_id: Option<i64>,
}

fn steps_and_branches() -> Schema {
    let step = References::to(steps.id).on_delete(ReferentialAction::Cascade);
    Schema::new()
        .table(steps)
        .table(define(branches).foreign_key(branches.step_id, step))
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1456
#[tokio::test]
async fn remove_add_pk() {
    #[derive(Table)]
    #[table(name = "Branch", ident = after)]
    struct After {
        #[column(primary_key, name = "stepId")]
        step_id: i64,
    }

    let step = References::to(steps.id).on_delete(ReferentialAction::Cascade);
    let to = Schema::new()
        .table(steps)
        .table(define(after).foreign_key(after.step_id, step));
    assert_eq!(
        migrate(&steps_and_branches(), &to).await,
        [
            "ALTER TABLE \"Branch\" DROP COLUMN \"id\";",
            "ALTER TABLE \"Branch\" ADD PRIMARY KEY (\"stepId\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1487
#[tokio::test]
async fn remove_add_pk_2() {
    #[derive(Table)]
    #[table(name = "Branch", ident = after)]
    struct After {
        #[column(name = "stepId")]
        step_id: Option<i64>,
        #[column(primary_key, name = "stepId2")]
        step_id2: i64,
    }

    let step = References::to(steps.id).on_delete(ReferentialAction::Cascade);
    let to = Schema::new()
        .table(steps)
        .table(define(after).foreign_key(after.step_id, step));
    assert_eq!(
        migrate(&steps_and_branches(), &to).await,
        [
            "ALTER TABLE \"Branch\" ADD COLUMN \"stepId2\" bigint;",
            "ALTER TABLE \"Branch\" DROP COLUMN \"id\";",
            "ALTER TABLE \"Branch\" ADD PRIMARY KEY (\"stepId2\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1522
#[tokio::test]
async fn alter_pk_from_single_to_composite_with_column_deletion() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        #[column(primary_key)]
        id: i64,
        age: Option<i32>,
        name: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        #[column(primary_key)]
        age: i32,
        #[column(primary_key)]
        name: String,
    }

    assert_eq!(
        migrate(&Schema::new().table(before), &Schema::new().table(after)).await,
        [
            "ALTER TABLE \"users\" DROP COLUMN \"id\";",
            "ALTER TABLE \"users\" ADD PRIMARY KEY (\"age\",\"name\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1573
#[tokio::test]
async fn alter_pk_from_composite_to_composite_with_column_deletion() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        id: Option<i64>,
        #[column(primary_key)]
        age: i32,
        #[column(primary_key)]
        name: String,
    }
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        #[column(primary_key)]
        id: i64,
        #[column(primary_key)]
        name: String,
    }

    assert_eq!(
        migrate(&Schema::new().table(before), &Schema::new().table(after)).await,
        [
            "ALTER TABLE \"users\" DROP COLUMN \"age\";",
            "ALTER TABLE \"users\" ADD PRIMARY KEY (\"id\",\"name\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2474
#[tokio::test]
async fn drop_column_with_pk_and_add_pk_to_another_column_1() {
    #[derive(Table)]
    #[table(name = "authors", ident = before)]
    struct Before {
        #[column(primary_key, sql_type = "varchar(64)")]
        publication_id: String,
        #[column(primary_key, sql_type = "varchar(10)")]
        author_id: String,
    }
    #[derive(Table)]
    #[table(name = "authors", ident = after)]
    struct After {
        #[column(primary_key, sql_type = "varchar(64)")]
        publication_id: String,
        #[column(primary_key, sql_type = "varchar(10)")]
        author_id: String,
        #[column(primary_key, sql_type = "varchar(64)")]
        orcid_id: String,
    }

    let from = Schema::new().table(before);
    assert_eq!(
        create(&from).await,
        [
            "CREATE TABLE \"authors\" (\n\t\"publication_id\" varchar(64),\n\t\"author_id\" varchar(10),\n\tCONSTRAINT \"authors_pkey\" PRIMARY KEY(\"publication_id\",\"author_id\")\n);\n",
        ]
    );
    assert_eq!(
        migrate(&from, &Schema::new().table(after)).await,
        [
            "ALTER TABLE \"authors\" ADD COLUMN \"orcid_id\" varchar(64);",
            "ALTER TABLE \"authors\" DROP CONSTRAINT \"authors_pkey\";",
            "ALTER TABLE \"authors\" ADD PRIMARY KEY (\"publication_id\",\"author_id\",\"orcid_id\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1625
#[tokio::test]
async fn alter_pk_from_single_to_composite_with_column_creation() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        #[column(primary_key)]
        id: i64,
        age: Option<i32>,
    }
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        #[column(primary_key)]
        id: i64,
        age: Option<i32>,
        #[column(primary_key, sql_type = "varchar")]
        name: String,
    }

    assert_eq!(
        migrate(&Schema::new().table(before), &Schema::new().table(after)).await,
        [
            "ALTER TABLE \"users\" ADD COLUMN \"name\" varchar;",
            "ALTER TABLE \"users\" DROP CONSTRAINT \"users_pkey\";",
            "ALTER TABLE \"users\" ADD PRIMARY KEY (\"id\",\"name\");",
        ]
    );
}

#[derive(Table)]
#[table(name = "users", ident = linked_users)]
struct LinkedUser {
    #[column(primary_key, sql_type = "serial")]
    id1: i32,
    id2: Option<i32>,
    id3: Option<i32>,
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1971
#[tokio::test]
async fn fk_8() {
    let definition = || define(linked_users).unique(linked_users.id2);
    let from = definition().foreign_key(linked_users.id3, linked_users.id1);
    let to = definition().foreign_key(linked_users.id3, linked_users.id2);
    assert_eq!(
        migrate(&Schema::new().table(from), &Schema::new().table(to)).await,
        [
            "ALTER TABLE \"users\" DROP CONSTRAINT \"users_id3_users_id1_fkey\";",
            "ALTER TABLE \"users\" ADD CONSTRAINT \"users_id3_users_id2_fkey\" FOREIGN KEY (\"id3\") REFERENCES \"users\"(\"id2\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1999
#[tokio::test]
async fn fk_9() {
    let definition = || define(linked_users).unique(linked_users.id2);
    let from = definition().foreign_key(
        linked_users.id3,
        References::to(linked_users.id1).name("fk1"),
    );
    let to = definition().foreign_key(
        linked_users.id3,
        References::to(linked_users.id2).name("fk1"),
    );
    assert_eq!(
        migrate(&Schema::new().table(from), &Schema::new().table(to)).await,
        [
            "ALTER TABLE \"users\" DROP CONSTRAINT \"fk1\", ADD CONSTRAINT \"fk1\" FOREIGN KEY (\"id3\") REFERENCES \"users\"(\"id2\");"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2133
#[tokio::test]
async fn fk_multistep_2() {
    #[derive(Table)]
    #[table(name = "users2")]
    struct User2 {
        #[column(primary_key, sql_type = "serial")]
        id3: i32,
        id2: Option<i32>,
    }

    let from = define(linked_users).foreign_key(linked_users.id2, linked_users.id1);
    let to = define(users2).foreign_key(users2.id2, users2.id3);
    assert_eq!(
        migrate(&Schema::new().table(from), &Schema::new().table(to)).await,
        [
            "CREATE TABLE \"users2\" (\n\t\"id3\" serial PRIMARY KEY,\n\t\"id2\" integer\n);\n",
            "DROP TABLE \"users\";",
            "ALTER TABLE \"users2\" ADD CONSTRAINT \"users2_id2_users2_id3_fkey\" FOREIGN KEY (\"id2\") REFERENCES \"users2\"(\"id3\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:2856
#[tokio::test]
async fn issue_6472_drop_column_that_is_in_constraint() {
    #[derive(Table)]
    #[table(name = "items", ident = before)]
    struct Before {
        #[column(primary_key)]
        id: i32,
        a: Option<i32>,
        b: Option<i32>,
    }
    #[derive(Table)]
    #[table(name = "items", ident = after)]
    struct After {
        #[column(primary_key)]
        id: i32,
        a: Option<i32>,
    }

    let from = define(before).check("items_a_b", sql!("{} > 0 and {} > 0", before.a, before.b));
    let to = define(after).check("items_a_b", sql!("{} > 0", after.a));
    assert_eq!(
        migrate(&Schema::new().table(from), &Schema::new().table(to)).await,
        [
            "ALTER TABLE \"items\" DROP COLUMN \"b\";",
            "ALTER TABLE \"items\" ADD CONSTRAINT \"items_a_b\" CHECK (\"a\" > 0);",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1121 and :1146, which are one form
// here. Postgres keeps `not null` on a column whose primary key is gone.
#[tokio::test]
async fn pk_5_and_6() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        #[column(primary_key)]
        name: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        name: Option<String>,
    }

    assert_eq!(
        migrate(&Schema::new().table(before), &Schema::new().table(after)).await,
        [
            "ALTER TABLE \"users\" DROP CONSTRAINT \"users_pkey\";",
            "ALTER TABLE \"users\" ALTER COLUMN \"name\" DROP NOT NULL;",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1547
#[tokio::test]
async fn alter_pk_from_composite_to_single_with_column_deletion() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        id: Option<i64>,
        #[column(primary_key)]
        age: Option<i32>,
        #[column(primary_key, sql_type = "varchar")]
        name: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        #[column(primary_key)]
        id: Option<i64>,
        age: Option<i32>,
    }

    assert_eq!(
        migrate(&Schema::new().table(before), &Schema::new().table(after)).await,
        [
            "ALTER TABLE \"users\" DROP COLUMN \"name\";",
            "ALTER TABLE \"users\" ADD PRIMARY KEY (\"id\");",
            "ALTER TABLE \"users\" ALTER COLUMN \"age\" DROP NOT NULL;",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1598
#[tokio::test]
async fn alter_pk_from_single_to_single_with_column_creation() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        #[column(primary_key)]
        id: Option<i64>,
        age: Option<i32>,
    }
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        id: Option<i64>,
        age: Option<i32>,
        #[column(primary_key, sql_type = "varchar")]
        name: Option<String>,
    }

    assert_eq!(
        migrate(&Schema::new().table(before), &Schema::new().table(after)).await,
        [
            "ALTER TABLE \"users\" ADD COLUMN \"name\" varchar;",
            "ALTER TABLE \"users\" DROP CONSTRAINT \"users_pkey\";",
            "ALTER TABLE \"users\" ADD PRIMARY KEY (\"name\");",
            "ALTER TABLE \"users\" ALTER COLUMN \"id\" DROP NOT NULL;",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-constraints.test.ts:1651
#[tokio::test]
async fn alter_pk_from_composite_to_composite_with_column_creation() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        #[column(primary_key)]
        id: Option<i64>,
        #[column(primary_key)]
        age: Option<i32>,
    }
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        #[column(primary_key)]
        id: Option<i64>,
        age: Option<i32>,
        #[column(primary_key, sql_type = "varchar")]
        name: Option<String>,
    }

    assert_eq!(
        migrate(&Schema::new().table(before), &Schema::new().table(after)).await,
        [
            "ALTER TABLE \"users\" ADD COLUMN \"name\" varchar;",
            "ALTER TABLE \"users\" DROP CONSTRAINT \"users_pkey\";",
            "ALTER TABLE \"users\" ADD PRIMARY KEY (\"id\",\"name\");",
            "ALTER TABLE \"users\" ALTER COLUMN \"age\" DROP NOT NULL;",
        ]
    );
}
