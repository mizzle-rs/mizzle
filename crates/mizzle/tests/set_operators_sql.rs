//! `union`, `intersect`, `except` and their `all` forms: the SQL text and
//! parameters, rendered with `to_sql()` and no database, and the row type.
//!
//! Drizzle renders `(<left>) union (<right>)`, and sorts by column names
//! without their table (`drizzle-orm/src/pg-core/dialect.ts:589`).

mod row_type;

use mizzle::prelude::*;
use row_type::assert_row;

#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod tables {
    use mizzle::Table;

    // The fields of Drizzle's `users` that the ported cases select
    // (`type-tests/pg/tables.ts:77`).
    #[derive(Table)]
    #[table(name = "users_table", ident = users)]
    pub struct User {
        id: i32,
        home_city: i32,
        class: String,
        age1: i32,
    }

    #[derive(Table)]
    #[table(name = "cities_table", ident = cities)]
    pub struct City {
        id: i32,
        name: String,
        population: Option<i32>,
    }

    /// Drizzle's view of the same name.
    #[derive(Table)]
    #[table(name = "new_yorkers")]
    pub struct NewYorker {
        user_id: i32,
        city_id: Option<i32>,
    }

    #[derive(Table)]
    #[table(subquery, name = "totals")]
    pub struct Total {
        id: i32,
        total: i64,
    }

    #[derive(Table)]
    #[table(subquery, name = "ids")]
    pub struct Id {
        id: i32,
    }
}

use tables::{City, User, cities, ids, new_yorkers, totals, users};

const USER_IDS: &str = r#"select "id" from "users_table""#;
const CITY_IDS: &str = r#"select "id" from "cities_table""#;

// drizzle-orm/type-tests/pg/set-operators.ts:17
#[test]
fn union_test() {
    let query = select((users.id,))
        .from(users)
        .union(select((users.id,)).from(users));
    assert_row::<(i32,), _, _, _>(&query);
    assert_eq!(
        query.to_sql(),
        (format!("({USER_IDS}) union ({USER_IDS})"), vec![])
    );
}

// drizzle-orm/type-tests/pg/set-operators.ts:28
#[test]
fn union_all_test() {
    let query = select((users.id, users.age1)).from(users).union_all(
        select((users.id, users.age1))
            .from(users)
            .left_join(cities, eq(users.id, cities.id)),
    );
    assert_row::<(i32, i32), _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        r#"(select "id", "age1" from "users_table") union all (select "users_table"."id", "users_table"."age1" from "users_table" left join "cities_table" on "users_table"."id" = "cities_table"."id")"#
    );
}

// drizzle-orm/type-tests/pg/set-operators.ts:44
#[test]
fn intersect_test() {
    let homes = || select((users.id, users.home_city)).from(users);
    let mapped = select((users.id, sql!(i32, "{}", users.home_city))).from(users);
    let query = homes().intersect(homes().intersect(mapped));
    assert_row::<(i32, i32), _, _, _>(&query);
    let side = r#"select "id", "home_city" from "users_table""#;
    assert_eq!(
        query.to_sql().0,
        format!("({side}) intersect (({side}) intersect ({side}))")
    );
}

// drizzle-orm/type-tests/pg/set-operators.ts:56
#[test]
fn intersect_all_test() {
    let query = select((users.id, users.class)).from(users).intersect(
        select((users.id, users.class))
            .from(users)
            .left_join(cities, eq(users.id, cities.id)),
    );
    assert_row::<(i32, String), _, _, _>(&query);
}

// drizzle-orm/type-tests/pg/set-operators.ts:67 and :78
#[test]
fn except_test() {
    let homes = select((users.id, users.home_city))
        .from(users)
        .except(select((users.id, sql!(i32, "{}", users.home_city))).from(users));
    assert_row::<(i32, i32), _, _, _>(&homes);

    let of_class = select((users.id, users.class))
        .from(users)
        .except(select((users.id, sql!(String, "{}", users.class))).from(users));
    assert_row::<(i32, String), _, _, _>(&of_class);
    assert_eq!(
        of_class.to_sql().0,
        r#"(select "id", "class" from "users_table") except (select "id", "class" from "users_table")"#
    );
}

// drizzle-orm/type-tests/pg/set-operators.ts:82. Drizzle's `union(a, b, c)`
// renders the same SQL as `a.union(b).union(c)`.
#[test]
fn union2_test() {
    let query = select(())
        .from(cities)
        .union(select(()).from(cities))
        .union(select(()).from(cities));
    assert_row::<City, _, _, _>(&query);
    let side = r#"select "id", "name", "population" from "cities_table""#;
    assert_eq!(
        query.to_sql().0,
        format!("(({side}) union ({side})) union ({side})")
    );
}

// drizzle-orm/type-tests/pg/set-operators.ts:93 and :113. A list of every
// column reads as a tuple here, so both sides list them.
#[test]
fn union_all_and_intersect_of_listed_columns() {
    let listed = || select((cities.id, cities.name, cities.population)).from(cities);
    assert_row::<(i32, String, Option<i32>), _, _, _>(&listed().union_all(listed()));
    assert_row::<(i32, String, Option<i32>), _, _, _>(
        &listed().intersect(listed()).intersect(listed()),
    );
}

// drizzle-orm/type-tests/pg/set-operators.ts:131
#[test]
fn intersect_all2_test() {
    let city_ids = || select((cities.id,)).from(cities);
    let query = city_ids()
        .union(city_ids().where_(sql!("")))
        .intersect_all(city_ids())
        .order_by(desc(cities.id))
        .limit(23);
    assert_row::<(i32,), _, _, _>(&query);
    assert_eq!(
        query.to_sql(),
        (
            format!(
                r#"(({CITY_IDS}) union ({CITY_IDS})) intersect all ({CITY_IDS}) order by "id" desc limit $1"#
            ),
            vec![Value::I64(23)]
        )
    );
}

// drizzle-orm/type-tests/pg/set-operators.ts:143 and :157
#[test]
fn except2_test_and_except_all2_test() {
    let new_yorker_ids = || select((new_yorkers.user_id,)).from(new_yorkers);
    assert_row::<(i32,), _, _, _>(&new_yorker_ids().except(new_yorker_ids()));

    let query = select((new_yorkers.user_id, new_yorkers.city_id))
        .from(new_yorkers)
        .except_all(
            select((new_yorkers.user_id, new_yorkers.city_id))
                .from(new_yorkers)
                .left_join(users, sql!("true")),
        );
    assert_row::<(i32, Option<i32>), _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        r#"(select "user_id", "city_id" from "new_yorkers") except all (select "new_yorkers"."user_id", "new_yorkers"."city_id" from "new_yorkers" left join "users_table" on true)"#
    );
}

// drizzle-orm/type-tests/pg/set-operators.ts:161 and :201
#[test]
fn unionfull() {
    let query = select(())
        .from(users)
        .union(select(()).from(users))
        .order_by(sql!(i32, ""))
        .limit(1)
        .offset(2);
    assert_row::<User, _, _, _>(&query);
    let side = r#"select "id", "home_city", "class", "age1" from "users_table""#;
    assert_eq!(
        query.to_sql(),
        (
            format!("({side}) union ({side}) limit $1 offset $2"),
            vec![Value::I64(1), Value::I64(2)]
        )
    );
}

// drizzle-orm/type-tests/pg/result-parity.ts:246, :250, :254, :258, :262, :266
#[test]
fn set_operators_as_methods() {
    let a = || select((users.id,)).from(users);
    let b = || select((cities.id,)).from(cities);

    for (query, operator) in [
        (a().union(b()), "union"),
        (a().union_all(b()), "union all"),
        (a().intersect(b()), "intersect"),
        (a().intersect_all(b()), "intersect all"),
        (a().except(b()), "except"),
        (a().except_all(b()), "except all"),
    ] {
        assert_row::<(i32,), _, _, _>(&query);
        assert_eq!(
            query.order_by(users.id).limit(5).to_sql(),
            (
                format!(r#"({USER_IDS}) {operator} ({CITY_IDS}) order by "id" limit $1"#),
                vec![Value::I64(5)]
            )
        );
    }
}

struct Union;

impl Alias for Union {
    const NAME: &'static str = "sqUnion";
}

// drizzle-orm/type-tests/pg/subquery.ts:100
#[test]
fn a_union_of_whole_rows_is_a_subquery() {
    let sq_union = cities.alias::<Union>();
    let query = select(()).from(
        select(())
            .from(cities)
            .union(select(()).from(cities))
            .as_(sq_union),
    );
    assert_row::<City, _, _, _>(&query);
    let side = r#"select "cities_table"."id", "cities_table"."name", "cities_table"."population" from "cities_table""#;
    assert_eq!(
        query.to_sql().0,
        format!(
            r#"select "sqUnion"."id", "sqUnion"."name", "sqUnion"."population" from (({side}) union ({side})) "sqUnion""#
        )
    );
}

// Each side keeps its own clauses, in its own parentheses.
#[test]
fn clauses_before_the_operator_stay_in_their_side() {
    let (sql, params) = select((users.id,))
        .from(users)
        .where_(gt(users.age1, 18))
        .order_by(users.age1)
        .limit(3)
        .union_all(
            select((cities.id,))
                .from(cities)
                .order_by(desc(cities.id))
                .limit(4),
        )
        .limit(5)
        .to_sql();
    assert_eq!(
        sql,
        r#"(select "id" from "users_table" where "users_table"."age1" > $1 order by "users_table"."age1" limit $2) union all (select "id" from "cities_table" order by "cities_table"."id" desc limit $3) limit $4"#
    );
    assert_eq!(
        params,
        [Value::I32(18), Value::I64(3), Value::I64(4), Value::I64(5)]
    );
}

// As in Drizzle, `order_by` and `limit` belong to the operators before them.
#[test]
fn an_operator_after_a_limit_combines_the_limited_rows() {
    let user_ids = || select((users.id,)).from(users);
    let (sql, _) = user_ids()
        .union(user_ids())
        .limit(5)
        .except(user_ids())
        .to_sql();
    assert_eq!(
        sql,
        format!("(({USER_IDS}) union ({USER_IDS}) limit $1) except ({USER_IDS})")
    );
}

// The type stays the same, so a loop can add sides chosen at run time.
#[test]
fn sides_can_be_added_in_a_loop() {
    let of_class = |class: &str| {
        select((users.id,))
            .from(users)
            .where_(eq(users.class, class))
    };
    let mut query = of_class("A").union(of_class("B"));
    for class in ["C", "D"] {
        query = query.union(of_class(class));
    }
    let (sql, params) = query.to_sql();
    assert_eq!(sql.matches(" union ").count(), 3);
    assert_eq!(params.len(), 4);
}

// Only the names of the result can sort it, in every form of a key.
#[test]
fn sort_keys_lose_their_table() {
    let total = || count().as_("total");
    let (sql, _) = select((users.id, total()))
        .from(users)
        .group_by(users.id)
        .union(
            select((cities.id, count()))
                .from(cities)
                .group_by(cities.id),
        )
        .order_by((desc(total()), users.id, asc(sql!(i32, "{}", users.id))))
        .to_sql();
    assert!(
        sql.ends_with(r#") order by "total" desc, "id", "id" asc"#),
        "{sql}"
    );
}

// Postgres takes the column names of the first select.
#[test]
fn a_subquery_names_the_expressions_of_the_first_side() {
    let counted = || select((users.id, count())).from(users).group_by(users.id);
    let combined = counted().union(counted()).union_all(counted());
    // Only a subquery names the table in the list.
    let expected = |id: &str| {
        let end = r#"from "users_table" group by "users_table"."id""#;
        let named = format!(r#"select {id}, count(*) as "total" {end}"#);
        let unnamed = format!("select {id}, count(*) {end}");
        format!("(({named}) union ({unnamed})) union all ({unnamed})")
    };

    let (sql, _) = select(()).from(combined.clone().as_(totals)).to_sql();
    assert_eq!(
        sql,
        format!(
            r#"select "totals"."id", "totals"."total" from ({}) "totals""#,
            expected(r#""users_table"."id""#)
        )
    );

    let (sql, _) = with([combined.as_cte(totals)])
        .select(())
        .from(cte(totals))
        .to_sql();
    assert_eq!(
        sql,
        format!(
            r#"with "totals" as ({}) select "totals"."id", "totals"."total" from "totals""#,
            expected(r#""id""#)
        )
    );
}

#[test]
fn a_condition_takes_a_union() {
    let all_ids = || {
        select((cities.id,))
            .from(cities)
            .union(select((new_yorkers.user_id,)).from(new_yorkers))
    };
    let union = r#"((select "cities_table"."id" from "cities_table") union (select "new_yorkers"."user_id" from "new_yorkers"))"#;

    let (sql, _) = delete(users).where_(in_array(users.id, all_ids())).to_sql();
    assert_eq!(
        sql,
        format!(r#"delete from "users_table" where "users_table"."id" in {union}"#)
    );
    let (sql, _) = delete(users).where_(exists(all_ids())).to_sql();
    assert_eq!(
        sql,
        format!(r#"delete from "users_table" where exists {union}"#)
    );
}

#[test]
fn both_sides_can_name_the_same_outer_table() {
    let lives_in = select((cities.id,))
        .from(cities)
        .correlated_with(users)
        .where_(eq(cities.id, users.home_city));
    let moved_to = select((new_yorkers.user_id,))
        .from(new_yorkers)
        .correlated_with(users)
        .where_(eq(new_yorkers.user_id, users.id));
    let (sql, _) = select((users.id,))
        .from(users)
        .where_(exists(lives_in.union(moved_to)))
        .to_sql();
    assert_eq!(
        sql,
        r#"select "id" from "users_table" where exists ((select "cities_table"."id" from "cities_table" where "cities_table"."id" = "users_table"."home_city") union (select "new_yorkers"."user_id" from "new_yorkers" where "new_yorkers"."user_id" = "users_table"."id"))"#
    );
}

// Drizzle puts the CTEs of a side into the parentheses of that side. A CTE for
// both sides goes in front of a query that reads the union as a subquery.
#[test]
fn ctes_belong_to_their_side() {
    let user_ids = select((users.id,)).from(users).as_cte(ids);
    let from_cte = || select(()).from(cte(ids));

    let (sql, _) = with([user_ids.clone()])
        .select(())
        .from(cte(ids))
        .union(select(()).from(cte(ids)))
        .to_sql();
    assert_eq!(
        sql,
        format!(
            r#"(with "ids" as ({USER_IDS}) select "ids"."id" from "ids") union (select "ids"."id" from "ids")"#
        )
    );

    let both = ids.alias::<Union>();
    let (sql, _) = with([user_ids])
        .select(())
        .from(from_cte().union(from_cte()).as_(both))
        .to_sql();
    assert_eq!(
        sql,
        format!(
            r#"with "ids" as ({USER_IDS}) select "sqUnion"."id" from ((select "ids"."id" from "ids") union (select "ids"."id" from "ids")) "sqUnion""#
        )
    );
}
