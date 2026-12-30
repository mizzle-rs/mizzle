//! Creating, changing and removing indexes, ported from Drizzle's
//! `drizzle-kit/tests/postgres/pg-indexes.test.ts`.

mod migration;

use jiff::civil::DateTime;
use migration::{create, migrate, statements};
use mizzle::prelude::*;
use mizzle::{Index, Schema, define};
use uuid::Uuid;

#[derive(Table)]
#[table(name = "users")]
struct User {
    #[column(primary_key, sql_type = "serial")]
    id: i32,
    name: Option<String>,
}

// drizzle-kit/tests/postgres/pg-indexes.test.ts:37 and :499. Drizzle's
// `t.name.desc()` is `desc(users.name).nulls_last()` here.
#[tokio::test]
async fn adding_basic_indexes() {
    let definition = define(users)
        .index(
            Index::on((desc(users.name).nulls_last(), asc(users.id).nulls_last()))
                .with("fillfactor", 70)
                .where_(sql!("name != 'alef'")),
        )
        .index(
            Index::on(users.name)
                .name("indx1")
                .using("hash")
                .with("fillfactor", 70),
        );

    assert_eq!(
        migrate(
            &Schema::new().table(users),
            &Schema::new().table(definition)
        )
        .await,
        [
            "CREATE INDEX \"users_name_id_index\" ON \"users\" (\"name\" DESC NULLS LAST,\"id\") WITH (fillfactor=70) WHERE name != 'alef';",
            "CREATE INDEX \"indx1\" ON \"users\" USING hash (\"name\") WITH (fillfactor=70);",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-indexes.test.ts:233
#[tokio::test]
async fn indexes_test_case_1() {
    #[derive(Table)]
    #[table(name = "users", ident = products)]
    struct Product {
        #[column(primary_key, default = sql!("gen_random_uuid()"))]
        id: Uuid,
        name: String,
        description: Option<String>,
        image_url: Option<String>,
        #[column(default = Some(true))]
        in_stock: Option<bool>,
    }

    let schema = Schema::new().table(
        define(products)
            .index(desc(products.id).nulls_first())
            .index(Index::on((products.id, products.image_url)).name("indx1"))
            .index(Index::on(products.id).name("indx4")),
    );

    assert_eq!(migrate(&schema, &schema).await, Vec::<String>::new());
    assert_eq!(
        create(&schema).await[1..],
        [
            "CREATE INDEX \"users_id_index\" ON \"users\" (\"id\" DESC);",
            "CREATE INDEX \"indx1\" ON \"users\" (\"id\",\"image_url\");",
            "CREATE INDEX \"indx4\" ON \"users\" (\"id\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-indexes.test.ts:656
#[tokio::test]
async fn index_8() {
    #[derive(Table)]
    #[table(name = "table1")]
    struct Usage {
        #[column(name = "eventAt", sql_type = "timestamp", default = sql!("now()"))]
        event_at: DateTime,
    }

    let index = Index::on(sql!(DateTime, "date_trunc('month', \"eventAt\")"))
        .name("usage_item_eventAt_month_idx");

    assert_eq!(
        create(&Schema::new().table(define(table1).index(index))).await,
        [
            "CREATE TABLE \"table1\" (\n\t\"eventAt\" timestamp DEFAULT now() NOT NULL\n);\n",
            "CREATE INDEX \"usage_item_eventAt_month_idx\" ON \"table1\" (date_trunc('month', \"eventAt\"));",
        ]
    );
}

// The four orders of a key. Postgres's default order is left out.
#[tokio::test]
async fn an_index_key_names_only_an_order_that_is_not_the_default() {
    let definition = define(users).index((
        asc(users.id).nulls_first(),
        desc(users.id).nulls_last(),
        asc(users.name),
        desc(users.name),
    ));

    assert_eq!(
        create(&Schema::new().table(definition)).await[1],
        "CREATE INDEX \"users_id_id_name_name_index\" ON \"users\" (\"id\" NULLS FIRST,\"id\" DESC NULLS LAST,\"name\",\"name\" DESC);"
    );
}

// drizzle-kit/tests/postgres/pg-indexes.test.ts:78
#[tokio::test]
async fn dropping_basic_index() {
    #[derive(Table)]
    #[table(name = "users", ident = people)]
    struct Person {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        name: Option<String>,
        id2: Option<i32>,
        name2: Option<String>,
    }

    let definition = define(people)
        .index(Index::on((desc(people.name).nulls_last(), people.id)).with("fillfactor", 70))
        .index(
            Index::on((desc(people.name2).nulls_last(), people.id2))
                .unique()
                .with("fillfactor", 70),
        );
    assert_eq!(
        migrate(
            &Schema::new().table(definition),
            &Schema::new().table(people)
        )
        .await,
        [
            "DROP INDEX \"users_name_id_index\";",
            "DROP INDEX \"users_name2_id2_index\";",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-indexes.test.ts:119 and :723
#[tokio::test]
async fn dropping_basic_index_in_other_schema() {
    #[derive(Table)]
    #[table(schema = "common", name = "filesystems_directories", ident = directories)]
    struct Directory {
        #[column(name = "filesystemId")]
        filesystem_id: Option<String>,
    }

    let with_index = Schema::new().table(define(directories).index(directories.filesystem_id));
    assert_eq!(
        create(&with_index).await,
        [
            "CREATE SCHEMA \"common\";\n",
            "CREATE TABLE \"common\".\"filesystems_directories\" (\n\t\"filesystemId\" text\n);\n",
            "CREATE INDEX \"filesystems_directories_filesystemId_index\" ON \"common\".\"filesystems_directories\" (\"filesystemId\");",
        ]
    );
    assert_eq!(
        migrate(&with_index, &Schema::new().table(directories)).await,
        ["DROP INDEX \"common\".\"filesystems_directories_filesystemId_index\";"]
    );
}

// drizzle-kit/tests/postgres/pg-indexes.test.ts:163 and :329
#[tokio::test]
async fn altering_indexes() {
    let name_desc = || desc(users.name).nulls_last();
    let id_desc = || desc(users.id).nulls_last();
    let from = define(users)
        .index(Index::on((users.name, users.id)).name("removeColumn"))
        .index(
            Index::on(name_desc())
                .name("addColumn")
                .with("fillfactor", 70),
        )
        .index(Index::on((name_desc(), sql!(String, "name"))).name("removeExpression"))
        .index(Index::on(id_desc()).name("addExpression"))
        .index(Index::on((id_desc(), sql!(String, "name"))).name("changeExpression"))
        .index(
            Index::on((name_desc(), users.id))
                .name("changeName")
                .with("fillfactor", 70),
        )
        .index(
            Index::on(users.name)
                .name("changeWith")
                .with("fillfactor", 70),
        )
        .index(Index::on(users.name).name("changeUsing"));
    let to = define(users)
        .index(Index::on(users.name).name("removeColumn"))
        .index(
            Index::on((name_desc(), users.id))
                .name("addColumn")
                .with("fillfactor", 70),
        )
        .index(Index::on(name_desc()).name("removeExpression"))
        .index(Index::on(id_desc()).name("addExpression"))
        .index(Index::on((id_desc(), sql!(String, "name desc"))).name("changeExpression"))
        .index(
            Index::on((name_desc(), sql!(String, "name")))
                .name("newName")
                .with("fillfactor", 70),
        )
        .index(
            Index::on(users.name)
                .name("changeWith")
                .with("fillfactor", 90),
        )
        .index(Index::on(users.name).name("changeUsing").using("hash"));

    assert_eq!(
        migrate(&Schema::new().table(from), &Schema::new().table(to)).await,
        [
            "DROP INDEX \"changeName\";",
            "DROP INDEX \"removeColumn\";",
            "CREATE INDEX \"removeColumn\" ON \"users\" (\"name\");",
            "DROP INDEX \"addColumn\";",
            "CREATE INDEX \"addColumn\" ON \"users\" (\"name\" DESC NULLS LAST,\"id\") WITH (fillfactor=70);",
            "DROP INDEX \"removeExpression\";",
            "CREATE INDEX \"removeExpression\" ON \"users\" (\"name\" DESC NULLS LAST);",
            "DROP INDEX \"changeExpression\";",
            "CREATE INDEX \"changeExpression\" ON \"users\" (\"id\" DESC NULLS LAST,name desc);",
            "DROP INDEX \"changeWith\";",
            "CREATE INDEX \"changeWith\" ON \"users\" (\"name\") WITH (fillfactor=90);",
            "DROP INDEX \"changeUsing\";",
            "CREATE INDEX \"changeUsing\" ON \"users\" USING hash (\"name\");",
            "CREATE INDEX \"newName\" ON \"users\" (\"name\" DESC NULLS LAST,name) WITH (fillfactor=70);",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-indexes.test.ts:281. Postgres has no operator class
// `test`, so the SQL only gets compared. An operator class is a part of a `sql!`.
#[test]
fn indexes_properties_that_should_not_trigger_push_changes() {
    let name_desc = || desc(users.name).nulls_last();
    let id_desc = || desc(users.id).nulls_last();
    let from = define(users)
        .index(Index::on((id_desc(), sql!(String, "name"))).name("changeExpression"))
        .index(Index::on(name_desc()).name("indx1"))
        .index(Index::on(name_desc()).name("indx2").where_(sql!("true")))
        .index(
            Index::on(sql!(String, "{} text_ops", users.name))
                .name("indx3")
                .where_(sql!("true")),
        )
        .index(
            Index::on(sql!(String, "lower(name)"))
                .name("indx4")
                .where_(sql!("true")),
        );
    let to = define(users)
        .index(Index::on((id_desc(), sql!(String, "name desc"))).name("changeExpression"))
        .index(Index::on(name_desc()).name("indx1"))
        .index(Index::on(name_desc()).name("indx2").where_(sql!("false")))
        .index(
            Index::on(sql!(String, "{} test", users.name))
                .name("indx3")
                .where_(sql!("true")),
        )
        .index(
            Index::on(sql!(String, "lower(id)"))
                .name("indx4")
                .where_(sql!("true")),
        );

    assert_eq!(
        statements(&Schema::new().table(from), &Schema::new().table(to)),
        [
            "DROP INDEX \"changeExpression\";",
            "CREATE INDEX \"changeExpression\" ON \"users\" (\"id\" DESC NULLS LAST,name desc);",
            "DROP INDEX \"indx2\";",
            "CREATE INDEX \"indx2\" ON \"users\" (\"name\" DESC NULLS LAST) WHERE false;",
            "DROP INDEX \"indx3\";",
            "CREATE INDEX \"indx3\" ON \"users\" (\"name\" test);",
            "DROP INDEX \"indx4\";",
            "CREATE INDEX \"indx4\" ON \"users\" (lower(id));",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-indexes.test.ts:447. The SQL only gets compared, as above.
#[test]
fn index_2() {
    let name_desc = || desc(users.name).nulls_last();
    let from = define(users)
        .index(Index::on(name_desc()).name("indx"))
        .index(Index::on(name_desc()).name("indx1"))
        .index(Index::on(sql!(String, "{} text_ops", users.name)).name("indx2"))
        .index(Index::on(sql!(String, "lower(name)")).name("indx3"));
    let to = define(users)
        .index(Index::on(name_desc()).name("indx"))
        .index(Index::on(name_desc()).name("indx1").where_(sql!("false")))
        .index(Index::on(sql!(String, "{} test", users.name)).name("indx2"))
        .index(Index::on(sql!(String, "lower({})", users.name)).name("indx3"))
        .index(Index::on(sql!(String, "lower(name)")).name("indx4"));

    assert_eq!(
        statements(&Schema::new().table(from), &Schema::new().table(to)),
        [
            "DROP INDEX \"indx1\";",
            "CREATE INDEX \"indx1\" ON \"users\" (\"name\" DESC NULLS LAST) WHERE false;",
            "DROP INDEX \"indx2\";",
            "CREATE INDEX \"indx2\" ON \"users\" (\"name\" test);",
            "DROP INDEX \"indx3\";",
            "CREATE INDEX \"indx3\" ON \"users\" (lower(\"name\"));",
            "CREATE INDEX \"indx4\" ON \"users\" (lower(name));",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-indexes.test.ts:680
#[tokio::test]
async fn index_9() {
    #[derive(Table)]
    #[table(name = "table1")]
    struct Account {
        email: String,
    }

    let on_expression = Index::on(sql!(String, "lower({})", table1.email))
        .name("email_unique_idx")
        .unique();
    let on_column = Index::on(table1.email).name("email_unique_idx").unique();
    let from = Schema::new().table(define(table1).index(on_expression));
    assert_eq!(
        create(&from).await[1],
        "CREATE UNIQUE INDEX \"email_unique_idx\" ON \"table1\" (lower(\"email\"));"
    );
    assert_eq!(
        migrate(&from, &Schema::new().table(define(table1).index(on_column))).await,
        [
            "DROP INDEX \"email_unique_idx\";",
            "CREATE UNIQUE INDEX \"email_unique_idx\" ON \"table1\" (\"email\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-indexes.test.ts:844
#[tokio::test]
async fn an_index_that_keeps_its_name_is_created_again_when_another_table_replaces_its_table() {
    #[derive(Table)]
    #[table(name = "users", ident = with_email)]
    struct WithEmail {
        id: Option<i32>,
        email: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "accounts")]
    struct Account {
        id: Option<i32>,
        contact: Option<String>,
    }

    let from = define(with_email).index(Index::on(with_email.email).name("email_idx"));
    let to = define(accounts).index(Index::on(accounts.contact).name("email_idx"));
    assert_eq!(
        migrate(&Schema::new().table(from), &Schema::new().table(to)).await,
        [
            "CREATE TABLE \"accounts\" (\n\t\"id\" integer,\n\t\"contact\" text\n);\n",
            "DROP TABLE \"users\";",
            "CREATE INDEX \"email_idx\" ON \"accounts\" (\"contact\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-indexes.test.ts:865
#[tokio::test]
async fn an_index_that_keeps_its_name_and_moves_to_another_table_is_dropped_and_created() {
    #[derive(Table)]
    #[table(name = "a")]
    struct First {
        x: Option<i32>,
    }
    #[derive(Table)]
    #[table(name = "b")]
    struct Second {
        x: Option<i32>,
    }

    let from = Schema::new()
        .table(define(a).index(Index::on(a.x).name("x_idx")))
        .table(b);
    let to = Schema::new()
        .table(a)
        .table(define(b).index(Index::on(b.x).name("x_idx")));
    assert_eq!(
        migrate(&from, &to).await,
        [
            "DROP INDEX \"x_idx\";",
            "CREATE INDEX \"x_idx\" ON \"b\" (\"x\");",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-indexes.test.ts:584
#[tokio::test]
async fn index_5() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "enum")]
    enum Kind {
        Text,
        NotText,
    }
    #[derive(Table)]
    #[table(name = "table1")]
    struct Table1 {
        column1: Option<i32>,
        column2: Option<i32>,
        column3: Option<i32>,
        column4: Option<bool>,
        column5: Option<Kind>,
        column6: Option<String>,
    }

    let definition = define(table1)
        .index(
            Index::on(table1.column1)
                .unique()
                .where_(eq(table1.column4, Some(true))),
        )
        .index(
            Index::on(table1.column2)
                .unique()
                .where_(eq(table1.column5, Some(Kind::Text))),
        )
        .index(
            Index::on(table1.column3)
                .unique()
                .where_(like(table1.column6, "text")),
        );
    assert_eq!(
        create(&Schema::new().table(definition)).await,
        [
            "CREATE TYPE \"enum\" AS ENUM('text', 'not_text');",
            "CREATE TABLE \"table1\" (\n\t\"column1\" integer,\n\t\"column2\" integer,\n\t\"column3\" integer,\n\t\"column4\" boolean,\n\t\"column5\" \"enum\",\n\t\"column6\" text\n);\n",
            "CREATE UNIQUE INDEX \"table1_column1_index\" ON \"table1\" (\"column1\") WHERE \"column4\" = true;",
            "CREATE UNIQUE INDEX \"table1_column2_index\" ON \"table1\" (\"column2\") WHERE \"column5\" = 'text';",
            "CREATE UNIQUE INDEX \"table1_column3_index\" ON \"table1\" (\"column3\") WHERE \"column6\" like 'text';",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-indexes.test.ts:624
#[tokio::test]
async fn index_6() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "enum")]
    enum Kind {
        Text,
        NotText,
        SomethingElse,
    }
    #[derive(Table)]
    #[table(name = "table1")]
    struct Table1 {
        column1: Option<i32>,
        column2: Option<bool>,
        column3: Option<Kind>,
    }

    let definition = define(table1)
        .index(
            Index::on(table1.column2)
                .unique()
                .where_(eq(table1.column2, Some(true))),
        )
        .index(
            Index::on(table1.column3)
                .unique()
                .where_(eq(table1.column3, Some(Kind::Text))),
        );
    assert_eq!(
        create(&Schema::new().table(definition)).await,
        [
            "CREATE TYPE \"enum\" AS ENUM('text', 'not_text', 'something_else');",
            "CREATE TABLE \"table1\" (\n\t\"column1\" integer,\n\t\"column2\" boolean,\n\t\"column3\" \"enum\"\n);\n",
            "CREATE UNIQUE INDEX \"table1_column2_index\" ON \"table1\" (\"column2\") WHERE \"column2\" = true;",
            "CREATE UNIQUE INDEX \"table1_column3_index\" ON \"table1\" (\"column3\") WHERE \"column3\" = 'text';",
        ]
    );
}
