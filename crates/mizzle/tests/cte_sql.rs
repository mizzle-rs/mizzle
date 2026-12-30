//! CTEs, `with "name" as (<query>) ..`: the SQL text and parameters, rendered
//! with `to_sql()` and no database.
//!
//! Drizzle renders them in `buildWithCTE`
//! (`drizzle-orm/src/pg-core/dialect.ts:125`).

mod row_type;

use mizzle::Cte;
use mizzle::prelude::*;
use row_type::assert_row;

#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod tables {
    use mizzle::Table;

    #[derive(Table)]
    #[table(name = "orders")]
    pub struct Order {
        #[column(primary_key)]
        id: i32,
        region: String,
        product: String,
        amount: i32,
        quantity: i32,
        #[column(name = "generatedText")]
        generated: Option<String>,
    }

    #[derive(Table)]
    #[table(subquery, name = "regional_sales")]
    pub struct RegionalSales {
        region: String,
        total_sales: i64,
    }

    #[derive(Table)]
    #[table(subquery, name = "top_regions")]
    pub struct TopRegion {
        region: String,
    }

    #[derive(Table)]
    #[table(subquery, name = "all_orders_with")]
    pub struct AnyOrder {
        id: i32,
        region: String,
        product: String,
        amount: i32,
        quantity: i32,
        generated: Option<String>,
    }

    #[derive(Table)]
    #[table(name = "users")]
    pub struct User {
        id: Option<i32>,
    }

    #[derive(Table)]
    #[table(subquery, name = "SOME_CTE", ident = some_cte)]
    pub struct SomeCte {
        id: Option<i32>,
    }

    #[derive(Table)]
    #[table(name = "providers")]
    pub struct Provider {
        id: i32,
        provider_name: String,
    }

    #[derive(Table)]
    #[table(subquery, name = "providers_sq", ident = provider_names)]
    pub struct ProviderName {
        name: String,
    }

    #[derive(Table)]
    #[table(subquery, name = "providers_sq", ident = provider_ids)]
    pub struct ProviderId {
        id: i32,
    }
}

use tables::{
    AnyOrder, Provider, ProviderId, ProviderName, RegionalSales, all_orders_with, orders,
    provider_ids, provider_names, providers, regional_sales, some_cte, top_regions, users,
};

/// What each region sold in orders over `amount`.
fn sales_over(amount: i32) -> Cte {
    select((orders.region, sql!(i64, "sum({})", orders.amount)))
        .from(orders)
        .where_(gt(orders.amount, amount))
        .group_by(orders.region)
        .as_cte(regional_sales)
}

const SALES: &str = r#""regional_sales" as (select "region", sum("amount") as "total_sales" from "orders" where "orders"."amount" > $1 group by "orders"."region")"#;

#[test]
fn select_from_a_cte() {
    let query = with([sales_over(100)])
        .select(())
        .from(cte(regional_sales))
        .where_(gt(regional_sales.total_sales, 5));

    assert_row::<RegionalSales, _, _, _>(&query);
    let (sql, params) = query.to_sql();
    assert_eq!(
        sql,
        format!(
            r#"with {SALES} select "regional_sales"."region", "regional_sales"."total_sales" from "regional_sales" where "regional_sales"."total_sales" > $2"#
        )
    );
    assert_eq!(params, [Value::I32(100), Value::I64(5)]);
}

#[test]
fn join_a_cte() {
    let query = with([sales_over(100)])
        .select((orders.id, regional_sales.total_sales))
        .from(orders)
        .left_join(
            cte(regional_sales),
            eq(regional_sales.region, orders.region),
        );

    assert_row::<(i32, Option<i64>), _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        format!(
            r#"with {SALES} select "orders"."id", "regional_sales"."total_sales" from "orders" left join "regional_sales" on "regional_sales"."region" = "orders"."region""#
        )
    );
}

// drizzle-orm/type-tests/pg/with.ts:58
#[test]
fn a_cte_reads_the_one_before_it() {
    let tenth = sql!(
        "(select sum({})/10 from {})",
        regional_sales.total_sales,
        cte(regional_sales)
    );
    let best = select((regional_sales.region,))
        .from(cte(regional_sales))
        .where_(gt(regional_sales.total_sales, tenth))
        .as_cte(top_regions);
    let regions = select((top_regions.region,)).from(cte(top_regions));

    let query = with([sales_over(100), best])
        .select((
            orders.region,
            orders.product,
            sql!(i64, "sum({})", orders.quantity),
            sql!(i64, "sum({})", orders.amount),
        ))
        .from(orders)
        .where_(in_array(orders.region, regions));

    assert_row::<(String, String, i64, i64), _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        format!(
            r#"with {SALES}, "top_regions" as (select "regional_sales"."region" from "regional_sales" where "regional_sales"."total_sales" > (select sum("regional_sales"."total_sales")/10 from "regional_sales")) select "region", "product", sum("quantity"), sum("amount") from "orders" where "orders"."region" in (select "top_regions"."region" from "top_regions")"#
        )
    );
}

// drizzle-orm/type-tests/pg/with.ts:70
#[test]
fn every_column_of_a_table_through_a_cte() {
    let all_orders = select((
        orders.id,
        orders.region,
        orders.product,
        orders.amount,
        orders.quantity,
        orders.generated.as_("generated"),
    ))
    .from(orders)
    .as_cte(all_orders_with);
    let query = with([all_orders]).select(()).from(cte(all_orders_with));

    assert_row::<AnyOrder, _, _, _>(&query);
    assert!(query.to_sql().0.starts_with(
        r#"with "all_orders_with" as (select "id", "region", "product", "amount", "quantity", "generatedText" as "generated" from "orders") select "all_orders_with"."id", "#
    ));
}

#[test]
fn select_distinct_with_a_cte() {
    let (sql, _) = with([sales_over(100)])
        .select_distinct((regional_sales.region,))
        .from(cte(regional_sales))
        .to_sql();

    assert_eq!(
        sql,
        format!(r#"with {SALES} select distinct "regional_sales"."region" from "regional_sales""#)
    );
}

// integration-tests/tests/pg/common-pt1.ts:2803
// Drizzle lists the column unqualified. Here a column of a CTE keeps its table
// name (decision #86).
#[test]
fn issue_4095() {
    let some_ids = select((users.id,)).from(users).as_cte(some_cte);
    let query = with([some_ids])
        .select_distinct((some_cte.id,))
        .from(cte(some_cte));

    let (sql, params) = query.to_sql();
    assert_eq!(
        sql,
        r#"with "SOME_CTE" as (select "id" from "users") select distinct "SOME_CTE"."id" from "SOME_CTE""#
    );
    assert!(params.is_empty());
}

#[test]
fn insert_with_a_cte() {
    let row = PartialRow::new(orders).set(
        orders.amount,
        sql!("(select count(*) from {})", cte(regional_sales)),
    );
    let (sql, params) = with([sales_over(100)])
        .insert(orders)
        .values(&row)
        .returning_columns((orders.id,))
        .to_sql();

    assert_eq!(
        sql,
        format!(
            r#"with {SALES} insert into "orders" ("id", "region", "product", "amount", "quantity", "generatedText") values (default, default, default, (select count(*) from "regional_sales"), default, default) returning "id""#
        )
    );
    assert_eq!(params, [Value::I32(100)]);
}

#[test]
fn update_with_a_cte() {
    let regions = select((regional_sales.region,)).from(cte(regional_sales));
    let query = with([sales_over(100)])
        .update(orders)
        .set(orders.quantity, 0)
        .where_(in_array(orders.region, regions));

    let (sql, params) = query.to_sql();
    assert_eq!(
        sql,
        format!(
            r#"with {SALES} update "orders" set "quantity" = $2 where "orders"."region" in (select "regional_sales"."region" from "regional_sales")"#
        )
    );
    assert_eq!(params, [Value::I32(100), Value::I32(0)]);
}

#[test]
fn update_from_a_cte() {
    let (sql, _) = with([sales_over(100)])
        .update(orders)
        .from(cte(regional_sales))
        .set(orders.quantity, 0)
        .where_(eq(regional_sales.region, orders.region))
        .to_sql();

    assert_eq!(
        sql,
        format!(
            r#"with {SALES} update "orders" set "quantity" = $2 from "regional_sales" where "regional_sales"."region" = "orders"."region""#
        )
    );
}

#[test]
fn delete_with_a_cte() {
    let regions = select((regional_sales.region,)).from(cte(regional_sales));
    let (sql, _) = with([sales_over(100)])
        .delete(orders)
        .where_(in_array(orders.region, regions))
        .returning_columns((orders.id,))
        .to_sql();

    assert_eq!(
        sql,
        format!(
            r#"with {SALES} delete from "orders" where "orders"."region" in (select "regional_sales"."region" from "regional_sales") returning "id""#
        )
    );
}

#[test]
fn a_subquery_has_its_own_ctes() {
    let regions = with([sales_over(100)])
        .select((regional_sales.region,))
        .from(cte(regional_sales));
    let (sql, _) = select((orders.id,))
        .from(orders)
        .where_(in_array(orders.region, regions))
        .to_sql();

    assert_eq!(
        sql,
        r#"select "id" from "orders" where "orders"."region" in (with "regional_sales" as (select "orders"."region", sum("orders"."amount") as "total_sales" from "orders" where "orders"."amount" > $1 group by "orders"."region") select "regional_sales"."region" from "regional_sales")"#
    );
}

#[test]
fn no_ctes_render_no_with() {
    let (sql, _) = with([]).select((orders.id,)).from(orders).to_sql();

    assert_eq!(sql, r#"select "id" from "orders""#);
}

// drizzle-orm/type-tests/pg/with.ts:337
#[test]
fn a_sql_query_as_a_cte() {
    let names = sql!("select provider_name as name from providers").as_cte(provider_names);
    let query = with([names]).select(()).from(cte(provider_names));

    assert_row::<ProviderName, _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        r#"with "providers_sq" as (select provider_name as name from providers) select "providers_sq"."name" from "providers_sq""#
    );
}

// Drizzle nests the column in an object. Here the struct is flat.
// drizzle-orm/type-tests/pg/with.ts:345
#[test]
fn a_sql_query_as_a_cte_of_another_column() {
    let ids = sql!("select id from providers").as_cte(provider_ids);
    let query = with([ids]).select(()).from(cte(provider_ids));

    assert_row::<ProviderId, _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        r#"with "providers_sq" as (select id from providers) select "providers_sq"."id" from "providers_sq""#
    );
}

struct Named;

impl Alias for Named {
    const NAME: &'static str = "named";
}

// The text names its tables itself, so columns of any table fit, and a
// condition does too.
#[test]
fn a_sql_query_as_a_cte_takes_tables_columns_values_and_conditions() {
    let named = providers.cte_alias::<Named>();
    let query = sql!(
        "select {}.* from {} join {} on {} = {} where {} and {}",
        providers,
        providers,
        orders,
        orders.id,
        providers.id,
        eq(providers.provider_name, "tea"),
        gt(orders.amount, 10)
    );
    let query = with([query.as_cte(named)])
        .select(())
        .from(cte(named))
        .where_(eq(named.id, 7));

    assert_row::<Provider, _, _, _>(&query);
    let (sql, params) = query.to_sql();
    assert_eq!(
        sql,
        r#"with "named" as (select "providers".* from "providers" join "orders" on "orders"."id" = "providers"."id" where "providers"."provider_name" = $1 and "orders"."amount" > $2) select "named"."id", "named"."provider_name" from "named" where "named"."id" = $3"#
    );
    assert_eq!(
        params,
        [Value::Text("tea".to_owned()), Value::I32(10), Value::I32(7)]
    );
}

#[test]
fn a_sql_query_as_a_cte_reads_the_cte_before_it() {
    let top = sql!(
        "select {} from {} order by {} desc limit 3",
        regional_sales.region,
        cte(regional_sales),
        regional_sales.total_sales
    );
    let (sql, _) = with([sales_over(100), top.as_cte(top_regions)])
        .select(())
        .from(cte(top_regions))
        .to_sql();

    assert_eq!(
        sql,
        format!(
            r#"with {SALES}, "top_regions" as (select "regional_sales"."region" from "regional_sales" order by "regional_sales"."total_sales" desc limit 3) select "top_regions"."region" from "top_regions""#
        )
    );
}
