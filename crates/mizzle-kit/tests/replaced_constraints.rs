//! Constraints and indexes that a migration replaces while it also removes what they
//! use. Drizzle's order of the statements fails in Postgres for most of these.

mod migration;

use migration::migrate;
use mizzle::prelude::*;
use mizzle::{Index, References, ReferentialAction, Schema, UniqueConstraint, define};

#[derive(Table)]
#[table(name = "users")]
struct User {
    #[column(primary_key)]
    id: i32,
    code: i32,
    kind: String,
}

#[derive(Table)]
#[table(name = "users", ident = users_without_code)]
struct UserWithoutCode {
    #[column(primary_key)]
    id: i32,
    kind: String,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    user_id: i32,
}

// Postgres drops the constraint together with the column. Drizzle drops it again.
#[tokio::test]
async fn a_unique_constraint_that_loses_a_column_is_only_added() {
    let from = define(users).unique(UniqueConstraint::on((users.code, users.kind)).name("one"));
    let to = define(users_without_code)
        .unique(UniqueConstraint::on(users_without_code.kind).name("one"));
    assert_eq!(
        migrate(&Schema::new().table(from), &Schema::new().table(to)).await,
        [
            "ALTER TABLE \"users\" DROP COLUMN \"code\";",
            "ALTER TABLE \"users\" ADD CONSTRAINT \"one\" UNIQUE(\"kind\");",
        ]
    );
}

// The same for a foreign key.
#[tokio::test]
async fn a_foreign_key_that_loses_its_column_is_only_added() {
    #[derive(Table)]
    #[table(name = "orders", ident = new_orders)]
    struct NewOrder {
        buyer_id: i32,
    }

    let from = define(orders).foreign_key(orders.user_id, References::to(users.id).name("buyer"));
    let to =
        define(new_orders).foreign_key(new_orders.buyer_id, References::to(users.id).name("buyer"));
    assert_eq!(
        migrate(
            &Schema::new().table(users).table(from),
            &Schema::new().table(users).table(to)
        )
        .await,
        [
            "ALTER TABLE \"orders\" ADD COLUMN \"buyer_id\" integer NOT NULL;",
            "ALTER TABLE \"orders\" DROP COLUMN \"user_id\";",
            "ALTER TABLE \"orders\" ADD CONSTRAINT \"buyer\" FOREIGN KEY (\"buyer_id\") REFERENCES \"users\"(\"id\");",
        ]
    );
}

// Drizzle finds a column in the expression of an index only when it is the whole text.
#[tokio::test]
async fn an_index_that_loses_a_column_of_an_expression_or_its_condition_is_only_created() {
    let from = define(users)
        .index(Index::on(sql!(i32, "abs({})", users.code)).name("by_expression"))
        .index(
            Index::on(users.kind)
                .name("by_condition")
                .where_(gt(users.code, 0)),
        );
    let to = define(users_without_code)
        .index(Index::on(users_without_code.id).name("by_expression"))
        .index(Index::on(users_without_code.kind).name("by_condition"));
    assert_eq!(
        migrate(&Schema::new().table(from), &Schema::new().table(to)).await,
        [
            "ALTER TABLE \"users\" DROP COLUMN \"code\";",
            "CREATE INDEX \"by_expression\" ON \"users\" (\"id\");",
            "CREATE INDEX \"by_condition\" ON \"users\" (\"kind\");",
        ]
    );
}

// `code` is a value here, not the column.
#[tokio::test]
async fn a_check_with_the_name_of_a_removed_column_in_a_text_is_replaced() {
    let from = define(users).check("kinds", eq(users.kind, "code"));
    let to =
        define(users_without_code).check("kinds", in_array(users_without_code.kind, ["code", "x"]));
    assert_eq!(
        migrate(&Schema::new().table(from), &Schema::new().table(to)).await,
        [
            "ALTER TABLE \"users\" DROP COLUMN \"code\";",
            "ALTER TABLE \"users\" DROP CONSTRAINT \"kinds\", ADD CONSTRAINT \"kinds\" CHECK (\"kind\" in ('code', 'x'));",
        ]
    );
}

// Postgres refuses to drop a column that a foreign key references.
#[tokio::test]
async fn a_foreign_key_is_dropped_before_the_column_that_it_references() {
    let buyer = || References::to(users.code).name("buyer");
    let from = Schema::new()
        .table(define(users).unique(users.code))
        .table(define(orders).foreign_key(orders.user_id, buyer()));
    let to = Schema::new()
        .table(users_without_code)
        .table(define(orders).foreign_key(
            orders.user_id,
            References::to(users_without_code.id).name("buyer"),
        ));
    assert_eq!(
        migrate(&from, &to).await,
        [
            "ALTER TABLE \"orders\" DROP CONSTRAINT \"buyer\";",
            "ALTER TABLE \"users\" DROP CONSTRAINT \"users_code_key\";",
            "ALTER TABLE \"users\" DROP COLUMN \"code\";",
            "ALTER TABLE \"orders\" ADD CONSTRAINT \"buyer\" FOREIGN KEY (\"user_id\") REFERENCES \"users\"(\"id\");",
        ]
    );
}

#[tokio::test]
async fn a_foreign_key_is_dropped_before_the_table_that_it_references() {
    #[derive(Table)]
    #[table(name = "people")]
    struct Person {
        #[column(primary_key)]
        id: i32,
    }

    let from = Schema::new()
        .table(users)
        .table(define(orders).foreign_key(orders.user_id, References::to(users.id).name("buyer")));
    let to = Schema::new()
        .table(people)
        .table(define(orders).foreign_key(orders.user_id, References::to(people.id).name("buyer")));
    assert_eq!(
        migrate(&from, &to).await,
        [
            "CREATE TABLE \"people\" (\n\t\"id\" integer PRIMARY KEY\n);\n",
            "ALTER TABLE \"orders\" DROP CONSTRAINT \"buyer\";",
            "DROP TABLE \"users\";",
            "ALTER TABLE \"orders\" ADD CONSTRAINT \"buyer\" FOREIGN KEY (\"user_id\") REFERENCES \"people\"(\"id\");",
        ]
    );
}

// Postgres refuses to drop a primary key, a unique constraint or a unique index that a
// foreign key uses, also when the foreign key itself does not change.
#[tokio::test]
async fn a_foreign_key_is_created_again_when_the_key_that_it_uses_is_replaced() {
    let from = Schema::new().table(define(users).unique(users.code)).table(
        define(orders)
            .foreign_key(orders.user_id, users.id)
            .foreign_key(
                orders.user_id,
                References::to(users.code).on_delete(ReferentialAction::Cascade),
            ),
    );
    let to = Schema::new()
        .table(
            define(users)
                .primary_key_name("pk_users")
                .unique(UniqueConstraint::on(users.code).nulls_not_distinct()),
        )
        .table(
            define(orders)
                .foreign_key(orders.user_id, users.id)
                .foreign_key(
                    orders.user_id,
                    References::to(users.code).on_delete(ReferentialAction::Cascade),
                ),
        );
    assert_eq!(
        migrate(&from, &to).await,
        [
            "ALTER TABLE \"orders\" DROP CONSTRAINT \"orders_user_id_users_id_fkey\";",
            "ALTER TABLE \"orders\" DROP CONSTRAINT \"orders_user_id_users_code_fkey\";",
            "ALTER TABLE \"users\" DROP CONSTRAINT \"users_pkey\";",
            "ALTER TABLE \"users\" ADD CONSTRAINT \"pk_users\" PRIMARY KEY(\"id\");",
            "ALTER TABLE \"users\" DROP CONSTRAINT \"users_code_key\";",
            "ALTER TABLE \"users\" ADD CONSTRAINT \"users_code_key\" UNIQUE NULLS NOT DISTINCT(\"code\");",
            "ALTER TABLE \"orders\" ADD CONSTRAINT \"orders_user_id_users_id_fkey\" FOREIGN KEY (\"user_id\") REFERENCES \"users\"(\"id\");",
            "ALTER TABLE \"orders\" ADD CONSTRAINT \"orders_user_id_users_code_fkey\" FOREIGN KEY (\"user_id\") REFERENCES \"users\"(\"code\") ON DELETE CASCADE;",
        ]
    );
}

#[tokio::test]
async fn a_foreign_key_is_created_again_when_a_unique_index_that_it_uses_is_replaced() {
    let with_index = |name: &str| {
        Schema::new()
            .table(define(users).index(Index::on(users.code).unique().name(name)))
            .table(define(orders).foreign_key(orders.user_id, users.code))
    };
    assert_eq!(
        migrate(&with_index("old"), &with_index("new")).await,
        [
            "ALTER TABLE \"orders\" DROP CONSTRAINT \"orders_user_id_users_code_fkey\";",
            "DROP INDEX \"old\";",
            "CREATE UNIQUE INDEX \"new\" ON \"users\" (\"code\");",
            "ALTER TABLE \"orders\" ADD CONSTRAINT \"orders_user_id_users_code_fkey\" FOREIGN KEY (\"user_id\") REFERENCES \"users\"(\"code\");",
        ]
    );
}

// Postgres drops the foreign key together with its table.
#[tokio::test]
async fn a_foreign_key_of_a_removed_table_needs_no_statement() {
    let from = Schema::new()
        .table(users)
        .table(define(orders).foreign_key(orders.user_id, users.id));
    assert_eq!(
        migrate(&from, &Schema::new().table(users)).await,
        ["DROP TABLE \"orders\";"]
    );
}

#[tokio::test]
async fn a_check_that_loses_a_column_with_a_space_in_its_name_is_only_added() {
    #[derive(Table)]
    #[table(name = "parcels", ident = before)]
    struct Before {
        #[column(name = "net weight")]
        net_weight: i32,
        weight: i32,
    }
    #[derive(Table)]
    #[table(name = "parcels", ident = after)]
    struct After {
        weight: i32,
    }

    let from = define(before).check("positive", gt(before.net_weight, 0));
    let to = define(after).check("positive", gt(after.weight, 0));
    assert_eq!(
        migrate(&Schema::new().table(from), &Schema::new().table(to)).await,
        [
            "ALTER TABLE \"parcels\" DROP COLUMN \"net weight\";",
            "ALTER TABLE \"parcels\" ADD CONSTRAINT \"positive\" CHECK (\"weight\" > 0);",
        ]
    );
}

#[tokio::test]
async fn a_foreign_key_can_name_the_columns_of_a_unique_constraint_in_another_order() {
    #[derive(Table)]
    #[table(name = "visits")]
    struct Visit {
        kind: String,
        code: i32,
    }

    let with_unique = |name: &str| {
        let unique = UniqueConstraint::on((users.code, users.kind)).name(name);
        Schema::new()
            .table(define(users).unique(unique))
            .table(define(visits).foreign_key((visits.kind, visits.code), (users.kind, users.code)))
    };
    assert_eq!(
        migrate(&with_unique("old"), &with_unique("new")).await,
        [
            "ALTER TABLE \"visits\" DROP CONSTRAINT \"visits_kind_code_users_kind_code_fkey\";",
            "ALTER TABLE \"users\" DROP CONSTRAINT \"old\";",
            "ALTER TABLE \"users\" ADD CONSTRAINT \"new\" UNIQUE(\"code\",\"kind\");",
            "ALTER TABLE \"visits\" ADD CONSTRAINT \"visits_kind_code_users_kind_code_fkey\" FOREIGN KEY (\"kind\",\"code\") REFERENCES \"users\"(\"kind\",\"code\");",
        ]
    );
}
