//! Inserts, updates and deletes as CTEs, and whole rows of a table as a CTE:
//! the SQL text and parameters, rendered with `to_sql()` and no database.
//!
//! The rows come from Drizzle's `type-tests/pg/with.ts`. That file checks only
//! types, so the SQL here is what `buildWithCTE`
//! (`drizzle-orm/src/pg-core/dialect.ts:125`) renders for them.

mod row_type;

use mizzle::prelude::*;
use row_type::assert_row;

#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod tables {
    use mizzle::Table;

    #[derive(Table)]
    #[table(name = "providers")]
    pub struct Provider {
        id: i32,
        #[column(name = "providerName")]
        provider_name: String,
    }

    #[derive(Table)]
    #[table(name = "products")]
    pub struct Product {
        id: i32,
        #[column(name = "productName")]
        product_name: String,
    }

    #[derive(Table)]
    #[table(name = "other_products")]
    pub struct OtherProduct {
        id: i32,
        #[column(name = "productName")]
        product_name: String,
    }

    /// The name of a product that a CTE wrote.
    #[derive(Table)]
    #[table(subquery, name = "written_names")]
    pub struct WrittenName {
        #[column(name = "productName")]
        product_name: String,
    }

    /// A product, and the other product it was updated from.
    #[derive(Table)]
    #[table(subquery, name = "updated_pairs")]
    pub struct UpdatedPair {
        id: i32,
        other_id: i32,
        upper_name: String,
    }
}

use tables::{
    Product, ProductTable, Provider, UpdatedPair, WrittenName, other_products, products, providers,
    updated_pairs, written_names,
};

/// Names the products that a CTE wrote.
struct Written;

impl Alias for Written {
    const NAME: &'static str = "written";
}

fn new_product() -> PartialRow<ProductTable> {
    PartialRow::new(products).set(products.product_name, "tea")
}

const INSERT: &str = r#"insert into "products" ("id", "productName") values (default, $1)"#;
const UPDATE: &str = r#"update "products" set "productName" = $1"#;
const DELETE: &str = r#"delete from "products""#;

// drizzle-orm/type-tests/pg/with.ts:70
#[test]
fn whole_rows_of_a_table_through_a_cte() {
    let written = products.cte_alias::<Written>();
    let newest = select(())
        .from(products)
        .order_by(desc(products.id))
        .limit(10)
        .as_cte(written);
    let query = with([newest])
        .select(())
        .from(cte(written))
        .where_(gt(written.id, 1));

    assert_row::<Product, _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        r#"with "written" as (select "id", "productName" from "products" order by "products"."id" desc limit $1) select "written"."id", "written"."productName" from "written" where "written"."id" > $2"#
    );
}

// drizzle-orm/type-tests/pg/with.ts:129, :136
#[test]
fn whole_inserted_rows_through_a_cte() {
    let written = products.cte_alias::<Written>();
    let inserted = insert(products)
        .values(&new_product())
        .returning()
        .as_cte(written);

    let query = with([inserted.clone()]).select(()).from(cte(written));
    assert_row::<Product, _, _, _>(&query);
    let (sql, params) = query.to_sql();
    assert_eq!(
        sql,
        format!(
            r#"with "written" as ({INSERT} returning "id", "productName") select "written"."id", "written"."productName" from "written""#
        )
    );
    assert_eq!(params, [Value::Text("tea".to_owned())]);

    let joined = with([inserted])
        .select(())
        .from(providers)
        .left_join(cte(written), eq(written.id, providers.id));
    assert_row::<(Provider, Option<Product>), _, _, _>(&joined);
    assert!(joined.to_sql().0.ends_with(
        r#" from "providers" left join "written" on "written"."id" = "providers"."id""#
    ));
}

// drizzle-orm/type-tests/pg/with.ts:150, :152
#[test]
fn listed_columns_of_inserted_rows_through_a_cte() {
    let inserted = insert(products)
        .values(&new_product())
        .returning_columns((products.product_name,))
        .as_cte(written_names);

    let query = with([inserted.clone()]).select(()).from(cte(written_names));
    assert_row::<WrittenName, _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        format!(
            r#"with "written_names" as ({INSERT} returning "productName") select "written_names"."productName" from "written_names""#
        )
    );

    let joined = with([inserted])
        .select(())
        .from(providers)
        .left_join(cte(written_names), sql!("true"));
    assert_row::<(Provider, Option<WrittenName>), _, _, _>(&joined);
}

// drizzle-orm/type-tests/pg/with.ts:195, :202
#[test]
fn whole_updated_rows_through_a_cte() {
    let written = products.cte_alias::<Written>();
    let updated = update(products)
        .set(products.product_name, "tea")
        .returning()
        .as_cte(written);

    let query = with([updated.clone()]).select(()).from(cte(written));
    assert_row::<Product, _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        format!(
            r#"with "written" as ({UPDATE} returning "id", "productName") select "written"."id", "written"."productName" from "written""#
        )
    );

    let joined = with([updated])
        .select(())
        .from(providers)
        .left_join(cte(written), sql!("true"));
    assert_row::<(Provider, Option<Product>), _, _, _>(&joined);
}

// drizzle-orm/type-tests/pg/with.ts:216, :222
#[test]
fn listed_columns_of_updated_rows_through_a_cte() {
    let updated = update(products)
        .set(products.product_name, "tea")
        .returning_columns((products.product_name,))
        .as_cte(written_names);

    let query = with([updated.clone()]).select(()).from(cte(written_names));
    assert_row::<WrittenName, _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        format!(
            r#"with "written_names" as ({UPDATE} returning "productName") select "written_names"."productName" from "written_names""#
        )
    );

    let joined = with([updated])
        .select(())
        .from(providers)
        .left_join(cte(written_names), sql!("true"));
    assert_row::<(Provider, Option<WrittenName>), _, _, _>(&joined);
}

// Drizzle nests an object per table. Here one flat struct has the columns of
// both, named apart.
// drizzle-orm/type-tests/pg/with.ts:235, :248
#[test]
fn rows_of_an_update_from_through_a_cte() {
    let updated = update(products)
        .from(other_products)
        .set(products.product_name, other_products.product_name)
        .where_(eq(products.id, other_products.id))
        .returning_columns((
            products.id,
            other_products.id.as_("other_id"),
            sql!(String, "upper({})", products.product_name),
        ))
        .as_cte(updated_pairs);

    let query = with([updated.clone()]).select(()).from(cte(updated_pairs));
    assert_row::<UpdatedPair, _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        r#"with "updated_pairs" as (update "products" set "productName" = "other_products"."productName" from "other_products" where "products"."id" = "other_products"."id" returning "products"."id", "other_products"."id" as "other_id", upper("products"."productName") as "upper_name") select "updated_pairs"."id", "updated_pairs"."other_id", "updated_pairs"."upper_name" from "updated_pairs""#
    );

    let joined = with([updated])
        .select(())
        .from(providers)
        .left_join(cte(updated_pairs), sql!("true"));
    assert_row::<(Provider, Option<UpdatedPair>), _, _, _>(&joined);
}

// drizzle-orm/type-tests/pg/with.ts:296, :303
#[test]
fn whole_deleted_rows_through_a_cte() {
    let written = products.cte_alias::<Written>();
    let deleted = delete(products).returning().as_cte(written);

    let query = with([deleted.clone()]).select(()).from(cte(written));
    assert_row::<Product, _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        format!(
            r#"with "written" as ({DELETE} returning "id", "productName") select "written"."id", "written"."productName" from "written""#
        )
    );

    let joined = with([deleted])
        .select(())
        .from(providers)
        .left_join(cte(written), sql!("true"));
    assert_row::<(Provider, Option<Product>), _, _, _>(&joined);
}

// drizzle-orm/type-tests/pg/with.ts:317, :319
#[test]
fn listed_columns_of_deleted_rows_through_a_cte() {
    let deleted = delete(products)
        .returning_columns((products.product_name,))
        .as_cte(written_names);

    let query = with([deleted.clone()]).select(()).from(cte(written_names));
    assert_row::<WrittenName, _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        format!(
            r#"with "written_names" as ({DELETE} returning "productName") select "written_names"."productName" from "written_names""#
        )
    );

    let joined = with([deleted])
        .select(())
        .from(providers)
        .left_join(cte(written_names), sql!("true"));
    assert_row::<(Provider, Option<WrittenName>), _, _, _>(&joined);
}

// An alias names such a CTE, which no query can read (the trybuild case
// `cte_without_returning`).
// drizzle-orm/type-tests/pg/with.ts:105, :187, :288
#[test]
fn a_write_without_returning_is_a_cte() {
    let query = |write| {
        let query = with([write]).select((providers.id,)).from(providers);
        query.to_sql().0
    };

    assert_eq!(
        query(insert(products).values(&new_product()).as_cte(Written)),
        format!(r#"with "written" as ({INSERT}) select "id" from "providers""#)
    );
    assert_eq!(
        query(
            update(products)
                .set(products.product_name, "tea")
                .as_cte(Written)
        ),
        format!(r#"with "written" as ({UPDATE}) select "id" from "providers""#)
    );
    assert_eq!(
        query(delete(products).as_cte(Written)),
        format!(r#"with "written" as ({DELETE}) select "id" from "providers""#)
    );
}

// `insert into .. values` without a row is not valid SQL.
#[test]
fn an_insert_of_no_rows_selects_none() {
    let no_rows: &[Product] = &[];
    let written = products.cte_alias::<Written>();
    let nothing = insert(products).values(no_rows).returning();
    let insert_nothing =
        r#"insert into "products" select where false returning "id", "productName""#;

    assert_eq!(nothing.to_sql().0, insert_nothing);
    let (sql, params) = with([nothing.as_cte(written)])
        .select((written.id,))
        .from(cte(written))
        .to_sql();
    assert_eq!(
        sql,
        format!(r#"with "written" as ({insert_nothing}) select "written"."id" from "written""#)
    );
    assert_eq!(params, []);
}
