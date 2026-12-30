//! Subqueries in `from` and in joins: the SQL text and parameters, rendered
//! with `to_sql()` and no database.
//!
//! Drizzle renders `(<query>) "name"`
//! (`drizzle-orm/src/pg-core/dialect.ts:369`).

mod row_type;

use mizzle::prelude::*;
use mizzle::{FromItem, StoredTable};
use row_type::assert_row;

#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod tables {
    use mizzle::Table;

    #[derive(Table)]
    #[table(name = "names")]
    pub struct User {
        id: i32,
        name: Option<String>,
        author_id: Option<i32>,
    }

    #[derive(Table)]
    #[table(schema = "shop", name = "orders")]
    pub struct Order {
        id: i64,
        user_id: i32,
        total: i64,
    }

    /// How many orders a user has.
    #[derive(Table)]
    #[table(subquery, name = "order_counts")]
    pub struct OrderCount {
        user_id: i32,
        #[column(name = "order_count")]
        count: i64,
    }

    #[derive(Table)]
    #[table(subquery, name = "n1")]
    pub struct NameCount {
        id: i32,
        name: Option<String>,
        author_id: Option<i32>,
        count1: i32,
    }

    #[derive(Table)]
    #[table(subquery, name = "n2")]
    pub struct TotalCount {
        id: i32,
        author_id: Option<i32>,
        total_count: i32,
    }

    #[derive(Table)]
    #[table(subquery, name = "sq1")]
    pub struct SameName {
        id: i32,
        name: Option<String>,
        id2: Option<i32>,
    }

    #[derive(Table)]
    #[table(subquery, name = "dynamic_sq")]
    pub struct UserId {
        id: i32,
    }

    // The tables of `type-tests/pg/tables.ts:546`.
    #[derive(Table)]
    #[table(name = "internal_staff", ident = internal_staff)]
    pub struct InternalStaff {
        user_id: i32,
    }

    #[derive(Table)]
    #[table(name = "custom_user", ident = custom_user)]
    pub struct CustomUser {
        id: i32,
    }

    #[derive(Table)]
    #[table(name = "ticket", ident = ticket)]
    pub struct Ticket {
        staff_id: i32,
    }

    /// A row of staff with its user, under the name of the staff table.
    #[derive(Table)]
    #[table(subquery, name = "internal_staff", ident = staff_with_user)]
    pub struct StaffWithUser {
        user_id: i32,
        id: Option<i32>,
    }
}

use tables::{
    OrderCount, OrderCountTable, OrderTable, SameName, StaffWithUser, Ticket, User, UserTable,
    custom_user, dynamic_sq, internal_staff, n1, n2, names as users, order_counts, orders, sq1,
    staff_with_user, ticket,
};

struct Big;

impl Alias for Big {
    const NAME: &'static str = "big";
}

/// The number of rows of the table or subquery `T`.
type RowCount<T> = Select<T, (), (Expr<i64, T>,)>;

/// The ids of the users, from the FROM set `S`.
type UserIds<S> = Select<S, (), (Column<UserTable, i32>,)>;

type OrderCounts = Select<OrderTable, (), (Column<OrderTable, i32>, Expr<i64, OrderTable>)>;

/// The number of orders over `total` of each user.
fn count_orders_over(total: i64) -> OrderCounts {
    select((orders.user_id, count()))
        .from(orders)
        .where_(gt(orders.total, total))
        .group_by(orders.user_id)
}

const COUNT_ORDERS: &str = r#"select "shop"."orders"."user_id", count(*) as "order_count" from "shop"."orders" where "shop"."orders"."total" > $1 group by "shop"."orders"."user_id""#;

#[test]
fn from_a_subquery() {
    let query = select(())
        .from(count_orders_over(100).as_(order_counts))
        .where_(gt(order_counts.count, 5))
        .order_by(desc(order_counts.count))
        .limit(3);

    assert_row::<OrderCount, _, _, _>(&query);
    let (sql, params) = query.to_sql();
    assert_eq!(
        sql,
        format!(
            r#"select "order_counts"."user_id", "order_counts"."order_count" from ({COUNT_ORDERS}) "order_counts" where "order_counts"."order_count" > $2 order by "order_counts"."order_count" desc limit $3"#
        )
    );
    assert_eq!(params, [Value::I64(100), Value::I64(5), Value::I64(3)]);
}

// Postgres would read a name that the subquery does not have from the query
// around it, if it stood there without its table.
#[test]
fn listed_columns_of_a_subquery_keep_their_table() {
    let subquery = count_orders_over(100).as_(order_counts);
    let (sql, _) = select((max(order_counts.count),)).from(subquery).to_sql();

    assert_eq!(
        sql,
        format!(r#"select max("order_counts"."order_count") from ({COUNT_ORDERS}) "order_counts""#)
    );
}

#[test]
fn join_a_subquery() {
    let query = select((users.id, order_counts.count))
        .from(users)
        .left_join(
            count_orders_over(100).as_(order_counts),
            eq(order_counts.user_id, users.id),
        );

    assert_row::<(i32, Option<i64>), _, _, _>(&query);
    let (sql, _) = query.to_sql();
    assert_eq!(
        sql,
        format!(
            r#"select "names"."id", "order_counts"."order_count" from "names" left join ({COUNT_ORDERS}) "order_counts" on "order_counts"."user_id" = "names"."id""#
        )
    );
}

#[test]
fn every_kind_of_join_takes_a_subquery() {
    let start = || select(()).from(users);
    let subquery = || count_orders_over(1).as_(order_counts);

    let (inner, _) = start()
        .inner_join(subquery(), eq(order_counts.user_id, users.id))
        .to_sql();
    let (right, _) = start()
        .right_join(subquery(), eq(order_counts.user_id, users.id))
        .to_sql();
    let (full, _) = start()
        .full_join(subquery(), eq(order_counts.user_id, users.id))
        .to_sql();

    assert!(inner.contains(r#" from "names" inner join (select "shop"."orders"."user_id", "#));
    assert!(right.contains(r#" from "names" right join (select "shop"."orders"."user_id", "#));
    assert!(full.contains(r#" from "names" full join (select "shop"."orders"."user_id", "#));
}

// Parameters are numbered in the order of the SQL text, across the queries.
#[test]
fn one_subquery_twice_under_an_alias() {
    let big = order_counts.alias::<Big>();
    let query = select(())
        .from(count_orders_over(0).as_(order_counts))
        .left_join(
            count_orders_over(500).as_(big),
            eq(big.user_id, order_counts.user_id),
        );

    assert_row::<(OrderCount, Option<OrderCount>), _, _, _>(&query);
    let (sql, params) = query.to_sql();
    assert_eq!(
        sql,
        format!(
            r#"select "order_counts"."user_id", "order_counts"."order_count", "big"."user_id", "big"."order_count" from ({COUNT_ORDERS}) "order_counts" left join ({}) "big" on "big"."user_id" = "order_counts"."user_id""#,
            COUNT_ORDERS.replace("$1", "$2")
        )
    );
    assert_eq!(params, [Value::I64(0), Value::I64(500)]);
}

// The rows of a whole table need no struct of their own: an alias of the
// table names them.
#[test]
fn whole_rows_under_an_alias_of_their_table() {
    let big = orders.alias::<Big>();
    let (sql, _) = select((users.id, big.total))
        .from(users)
        .inner_join(
            select(())
                .from(orders)
                .where_(gt(orders.total, 500))
                .as_(big),
            eq(big.user_id, users.id),
        )
        .to_sql();

    assert_eq!(
        sql,
        r#"select "names"."id", "big"."total" from "names" inner join (select "shop"."orders"."id", "shop"."orders"."user_id", "shop"."orders"."total" from "shop"."orders" where "shop"."orders"."total" > $1) "big" on "big"."user_id" = "names"."id""#
    );
}

#[test]
fn a_subquery_in_a_subquery() {
    let big = order_counts.alias::<Big>();
    let over_five = select(())
        .from(count_orders_over(100).as_(order_counts))
        .where_(gt(order_counts.count, 5));
    let (sql, params) = select(()).from(over_five.as_(big)).to_sql();

    assert_eq!(
        sql,
        format!(
            r#"select "big"."user_id", "big"."order_count" from (select "order_counts"."user_id", "order_counts"."order_count" from ({COUNT_ORDERS}) "order_counts" where "order_counts"."order_count" > $2) "big""#
        )
    );
    assert_eq!(params, [Value::I64(100), Value::I64(5)]);
}

// Columns are read by name. So two of one type that are listed in the wrong
// order still read right, and a name that is no field is an error in Postgres.
#[test]
fn a_name_in_the_list_is_kept() {
    let swapped = select((
        users.id.as_("total_count"),
        users.author_id,
        sql!(i32, "1").as_("id"),
    ))
    .from(users);
    let (sql, _) = select(()).from(swapped.as_(n2)).to_sql();

    assert_eq!(
        sql,
        r#"select "n2"."id", "n2"."author_id", "n2"."total_count" from (select "names"."id" as "total_count", "names"."author_id", 1 as "id" from "names") "n2""#
    );
}

#[test]
fn a_subquery_in_a_condition_reads_a_subquery() {
    let frequent_buyers =
        select((order_counts.user_id,)).from(count_orders_over(100).as_(order_counts));
    let (sql, _) = select((users.id,))
        .from(users)
        .where_(in_array(users.id, frequent_buyers))
        .to_sql();

    assert_eq!(
        sql,
        format!(
            r#"select "id" from "names" where "names"."id" in (select "order_counts"."user_id" from ({COUNT_ORDERS}) "order_counts")"#
        )
    );
}

#[test]
fn a_subquery_correlated_with_a_subquery() {
    let (sql, _) = select(())
        .from(count_orders_over(100).as_(order_counts))
        .where_(exists(
            select(())
                .from(users)
                .correlated_with(order_counts)
                .where_(eq(users.id, order_counts.user_id)),
        ))
        .to_sql();

    assert!(sql.ends_with(
        r#" "order_counts" where exists (select "names"."id", "names"."name", "names"."author_id" from "names" where "names"."id" = "order_counts"."user_id")"#
    ));
}

// drizzle-orm/type-tests/pg/subquery.ts:54
#[test]
fn type_join_of_two_subqueries() {
    let count_per_name = select((
        users.id,
        users.name,
        users.author_id,
        sql!(i32, "count(1)::int").as_("count1"),
    ))
    .from(users)
    .group_by((users.id, users.name, users.author_id));
    let count_per_author = select((
        users.id,
        users.author_id,
        sql!(i32, "count(1)::int").as_("total_count"),
    ))
    .from(users)
    .group_by((users.id, users.author_id));

    let query = select((n1.name, n1.author_id, n1.count1, n2.total_count))
        .from(count_per_name.as_(n1))
        .inner_join(
            count_per_author.as_(n2),
            and([eq(n2.id, n1.id), eq(n2.author_id, n1.author_id)]),
        );

    assert_row::<(Option<String>, Option<i32>, i32, i32), _, _, _>(&query);
    let (sql, _) = query.to_sql();
    assert_eq!(
        sql,
        r#"select "n1"."name", "n1"."author_id", "n1"."count1", "n2"."total_count" from (select "names"."id", "names"."name", "names"."author_id", count(1)::int as "count1" from "names" group by "names"."id", "names"."name", "names"."author_id") "n1" inner join (select "names"."id", "names"."author_id", count(1)::int as "total_count" from "names" group by "names"."id", "names"."author_id") "n2" on (("n2"."id" = "n1"."id") and ("n2"."author_id" = "n1"."author_id"))"#
    );
}

// drizzle-orm/type-tests/pg/subquery.ts:80
// Drizzle lists `names2.id` without a name, which Postgres rejects as
// ambiguous beside `users.id`.
#[test]
fn type_subquery_of_a_join() {
    struct Names2;

    impl Alias for Names2 {
        const NAME: &'static str = "names2";
    }

    let names2 = users.alias::<Names2>();
    let same_names = select((users.id, users.name, names2.id.as_("id2")))
        .from(users)
        .left_join(names2, eq(users.name, names2.name));
    let query = select(()).from(same_names.as_(sq1));

    assert_row::<SameName, _, _, _>(&query);
    let (sql, _) = query.to_sql();
    assert_eq!(
        sql,
        r#"select "sq1"."id", "sq1"."name", "sq1"."id2" from (select "names"."id", "names"."name", "names2"."id" as "id2" from "names" left join "names" "names2" on "names"."name" = "names2"."name") "sq1""#
    );
}

// drizzle-orm/type-tests/pg/subquery.ts:93
// Drizzle refuses to use an expression without a name. Here it takes the name
// of the struct's field.
#[test]
fn type_expression_without_a_name() {
    let (sql, _) = select((n2.total_count,))
        .from(
            select((users.id, users.author_id, sql!(i32, "count(1)::int")))
                .from(users)
                .as_(n2),
        )
        .to_sql();

    assert_eq!(
        sql,
        r#"select "n2"."total_count" from (select "names"."id", "names"."author_id", count(1)::int as "total_count" from "names") "n2""#
    );
}

// drizzle-orm/type-tests/pg/subquery.ts:133
#[test]
fn type_count_of_a_dynamic_subquery() {
    let dynamic = select((users.id,)).from(users);
    let query = select((sql!(i64, "count(1)"),)).from(dynamic.as_(dynamic_sq));

    assert_row::<(i64,), _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        r#"select count(1) from (select "names"."id" from "names") "dynamic_sq""#
    );
}

// drizzle-orm/type-tests/pg/subquery.ts:139
#[test]
fn type_join_of_a_dynamic_subquery() {
    let dynamic = select((users.id,)).from(users);
    let query = select((users.id,))
        .from(users)
        .left_join(dynamic.as_(dynamic_sq), sql!("true"));

    assert_row::<(i32,), _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        r#"select "names"."id" from "names" left join (select "names"."id" from "names") "dynamic_sq" on true"#
    );
}

/// Counts the rows of any table or subquery.
fn count_of<F: FromItem>(item: F) -> RowCount<F::Table> {
    select((count(),)).from(item)
}

// drizzle-orm/type-tests/pg/subquery.ts:148
#[test]
fn type_count_of_a_generic_subquery() {
    let dynamic = select((users.id,)).from(users);

    assert_eq!(
        count_of(dynamic.as_(dynamic_sq)).to_sql().0,
        r#"select count(*) from (select "names"."id" from "names") "dynamic_sq""#
    );
    assert_eq!(
        count_of(users).to_sql().0,
        r#"select count(*) from "names""#
    );
}

/// Joins any table or subquery to the users.
fn user_ids_joined_with<F: FromItem>(item: F) -> UserIds<(UserTable, Option<F::Table>)> {
    select((users.id,))
        .from(users)
        .left_join(item, sql!("true"))
}

// drizzle-orm/type-tests/pg/subquery.ts:151
#[test]
fn type_join_of_a_generic_subquery() {
    let dynamic = select((users.id,)).from(users);

    assert!(
        user_ids_joined_with(dynamic.as_(dynamic_sq))
            .to_sql()
            .0
            .ends_with(r#" left join (select "names"."id" from "names") "dynamic_sq" on true"#)
    );
}

// drizzle-orm/type-tests/pg/subquery.ts:185 and :188
#[test]
fn type_whole_rows_of_a_generic_table() {
    fn select_from<T: StoredTable>(table: T) -> Select<T> {
        select(()).from(table)
    }
    let query = select_from(users);

    assert_row::<User, _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        r#"select "id", "name", "author_id" from "names""#
    );
}

/// The tables that `ids_of` takes, Drizzle's `typeof users | typeof posts`.
trait HasId: StoredTable {
    type Id;

    fn id(&self) -> Column<Self, Self::Id>;
}

impl HasId for UserTable {
    type Id = i32;

    fn id(&self) -> Column<Self, i32> {
        self.id
    }
}

impl HasId for OrderTable {
    type Id = i64;

    fn id(&self) -> Column<Self, i64> {
        self.id
    }
}

/// Lists the ids of either table.
fn ids_of<T: HasId>(table: T) -> Select<T, (), (Column<T, T::Id>,)>
where
    T::Id: FromValue,
{
    select((table.id(),)).from(table)
}

// drizzle-orm/type-tests/pg/subquery.ts:191
#[test]
fn type_a_column_of_one_of_two_tables() {
    let user_ids = ids_of(users);
    assert_row::<(i32,), _, _, _>(&user_ids);
    assert_eq!(user_ids.to_sql().0, r#"select "id" from "names""#);

    let order_ids = ids_of(orders);
    assert_row::<(i64,), _, _, _>(&order_ids);
    assert_eq!(order_ids.to_sql().0, r#"select "id" from "shop"."orders""#);
}

// drizzle-orm/type-tests/pg/tables.ts:571
// Drizzle's row keeps the two tables of the subquery apart. Here one struct
// names its columns (decision #86).
#[test]
fn type_left_join_of_a_subquery_with_a_left_join() {
    let staff = select((internal_staff.user_id, custom_user.id))
        .from(internal_staff)
        .left_join(custom_user, eq(internal_staff.user_id, custom_user.id));
    let query = select(()).from(ticket).left_join(
        staff.as_(staff_with_user),
        eq(staff_with_user.user_id, ticket.staff_id),
    );

    assert_row::<(Ticket, Option<StaffWithUser>), _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        r#"select "ticket"."staff_id", "internal_staff"."user_id", "internal_staff"."id" from "ticket" left join (select "internal_staff"."user_id", "custom_user"."id" from "internal_staff" left join "custom_user" on "internal_staff"."user_id" = "custom_user"."id") "internal_staff" on "internal_staff"."user_id" = "ticket"."staff_id""#
    );
}

// drizzle-orm/type-tests/pg/subquery.ts:194
#[test]
fn type_join_of_a_generic_table() {
    let query = user_ids_joined_with(orders);

    assert_row::<(i32,), _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        r#"select "names"."id" from "names" left join "shop"."orders" on true"#
    );
}

#[test]
fn a_query_type_names_the_struct_of_the_subquery() {
    let _: Select<(UserTable, Option<OrderCountTable>)> = select(()).from(users).left_join(
        count_orders_over(1).as_(order_counts),
        eq(order_counts.user_id, users.id),
    );
}
