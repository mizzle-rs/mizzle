//! When a group in a column list reads as one `Option`, ported from
//! Drizzle's `type-tests/pg/nested-group-nullability.ts`: when all its columns
//! are of one table that an outer join can leave without a row.

mod row_type;

use mizzle::ColumnList;
use mizzle::prelude::*;
use row_type::assert_row;

#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod tables {
    use mizzle::Table;

    #[derive(Table)]
    #[table(name = "cities_ngn", ident = cities)]
    pub struct City {
        id: i32,
        name: String,
        state: Option<String>,
        zip: Option<String>,
    }

    #[derive(Table)]
    #[table(name = "users_ngn", ident = users)]
    pub struct User {
        id: i32,
        name: String,
        bio: Option<String>,
        city_id: Option<i32>,
    }

    #[derive(Table)]
    #[table(name = "owners_ngn", ident = owners)]
    pub struct Owner {
        id: i32,
        desk_id: Option<i32>,
    }

    #[derive(Table)]
    #[table(name = "desks_ngn", ident = desks)]
    pub struct Desk {
        id: i32,
        label: Option<String>,
        floor: Option<String>,
    }

    #[derive(Table)]
    #[table(name = "tickets_ngn", ident = tickets)]
    pub struct Ticket {
        id: i32,
        owner_id: Option<i32>,
    }

    #[derive(Table)]
    #[table(subquery, name = "crew")]
    pub struct Crew {
        owner_id: i32,
        label: Option<String>,
        floor: Option<String>,
    }

    #[derive(Table)]
    #[table(view, name = "crew_ngn_v", ident = crew_view)]
    pub struct CrewView {
        owner_id: i32,
        label: Option<String>,
        floor: Option<String>,
    }
}

use tables::{CityTable, UserTable, cities, crew, crew_view, desks, owners, tickets, users};

/// The query of most cases: a list of users with their city or without one.
fn users_with_cities<C: ColumnList>(columns: C) -> Select<(UserTable, Option<CityTable>), (), C> {
    select(columns)
        .from(users)
        .left_join(cities, eq(users.city_id, cities.id))
}

// drizzle-orm/type-tests/pg/nested-group-nullability.ts:34
#[test]
fn e1_columns_of_the_from_table() {
    let query = select((users.id, (users.bio, users.name))).from(users);
    assert_row::<(i32, (Option<String>, String)), _, _, _>(&query);
}

// drizzle-orm/type-tests/pg/nested-group-nullability.ts:39 and :44
#[test]
fn e2_columns_of_two_tables() {
    let not_null_first = users_with_cities((users.id, (users.name, cities.id)));
    assert_row::<(i32, (String, Option<i32>)), _, _, _>(&not_null_first);

    let nullable_first = users_with_cities((users.id, (users.bio, cities.id)));
    assert_row::<(i32, (Option<String>, Option<i32>)), _, _, _>(&nullable_first);
}

// drizzle-orm/type-tests/pg/nested-group-nullability.ts:49
#[test]
fn e3_only_sql_expressions() {
    let query = users_with_cities((users.id, (sql!(i32, "1"), sql!(i32, "2"))));
    assert_row::<(i32, (i32, i32)), _, _, _>(&query);
}

// drizzle-orm/type-tests/pg/nested-group-nullability.ts:54
#[test]
fn e4_columns_of_the_left_joined_table() {
    let query = users_with_cities((users.name, (cities.state, cities.zip)));
    assert_row::<(String, Option<(Option<String>, Option<String>)>), _, _, _>(&query);
}

// drizzle-orm/type-tests/pg/nested-group-nullability.ts:59
#[test]
fn e5_a_left_joined_column_and_a_sql_expression() {
    let query = users_with_cities((users.name, (cities.state, sql!(i32, "3"))));
    assert_row::<(String, Option<(Option<String>, i32)>), _, _, _>(&query);
}

// drizzle-orm/type-tests/pg/nested-group-nullability.ts:64
#[test]
fn e7_columns_of_an_inner_joined_table() {
    let query = select((users.name, (cities.state, cities.zip)))
        .from(users)
        .inner_join(cities, eq(users.city_id, cities.id));
    assert_row::<(String, (Option<String>, Option<String>)), _, _, _>(&query);
}

// drizzle-orm/type-tests/pg/nested-group-nullability.ts:69
// Drizzle's subquery keeps the names of its two tables. Here one struct names
// its columns (decision #86).
#[test]
fn e8_columns_of_a_left_joined_subquery() {
    let crew_sub = select((owners.id.as_("owner_id"), desks.label, desks.floor))
        .from(owners)
        .inner_join(desks, eq(owners.desk_id, desks.id))
        .as_(crew);
    let query = select((tickets.id, (crew.label, crew.floor)))
        .from(tickets)
        .left_join(crew_sub, eq(crew.owner_id, tickets.owner_id));
    assert_row::<(i32, Option<(Option<String>, Option<String>)>), _, _, _>(&query);
}

// drizzle-orm/type-tests/pg/nested-group-nullability.ts:74
#[test]
fn e9_columns_of_a_left_joined_view() {
    let query = select((tickets.id, (crew_view.label, crew_view.floor)))
        .from(tickets)
        .left_join(crew_view, eq(crew_view.owner_id, tickets.owner_id));
    assert_row::<(i32, Option<(Option<String>, Option<String>)>), _, _, _>(&query);
}
