//! Functions that take a query and add clauses to it. In Drizzle this needs
//! `$dynamic()`, because its builders otherwise lose each method once it was
//! called. Here every query is one type before and after a clause, so a plain
//! function does it.

use mizzle::prelude::*;
use mizzle::type_rules::{InScope, OneSelect};
use mizzle::{FromSet, WholeRows};

#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod tables {
    use mizzle::Table;

    // The tables of `type-tests/pg/dynamic-constraints.ts:23`.
    #[derive(Table)]
    #[table(name = "dyn_users", ident = users)]
    pub struct User {
        id: i32,
        name: String,
        age: Option<i32>,
    }

    #[derive(Table)]
    #[table(name = "dyn_tags", ident = tags)]
    pub struct Tag {
        id: i32,
        pet_id: Option<i32>,
    }

    #[derive(Table)]
    #[table(name = "dyn_pets", ident = pets)]
    pub struct Pet {
        id: i32,
        owner_id: i32,
        name: Option<String>,
    }
}

use tables::{PetTable, TagTable, User, UserTable, pets, tags, users};

fn first_user<S: FromSet, D, C: OneSelect, I>(query: Select<S, D, C>) -> Select<S, D, C>
where
    UserTable: InScope<S, I>,
{
    query.where_(eq(users.id, 1))
}

// drizzle-orm/type-tests/pg/dynamic-constraints.ts:41 and :43
#[test]
fn a_helper_filters_a_select_and_a_join() {
    let one_table: Select<UserTable> = first_user(select(()).from(users));
    assert_eq!(
        one_table.to_sql().0,
        r#"select "id", "name", "age" from "dyn_users" where "dyn_users"."id" = $1"#
    );

    let joined: Select<(UserTable, Option<PetTable>)> = first_user(
        select(())
            .from(users)
            .left_join(pets, eq(users.id, pets.owner_id)),
    );
    assert!(joined.to_sql().0.ends_with(
        r#" left join "dyn_pets" on "dyn_users"."id" = "dyn_pets"."owner_id" where "dyn_users"."id" = $1"#
    ));
}

fn skip_conflicts<T: Table, D>(query: Insert<T, D>) -> Insert<T, D> {
    query.on_conflict_do_nothing(DoNothing::any())
}

// drizzle-orm/type-tests/pg/dynamic-constraints.ts:47 and :51
// Drizzle's helper takes the insert after `returning`. Here `returning` ends
// the clauses, so it comes after the helper.
#[test]
fn a_helper_adds_on_conflict_to_an_insert() {
    let row = PartialRow::new(users).set(users.name, "a");
    let insert = || skip_conflicts(insert(users).values(&row));

    let whole_rows: InsertReturning<UserTable, User> = insert().returning();
    assert_eq!(
        whole_rows.to_sql().0,
        r#"insert into "dyn_users" ("id", "name", "age") values (default, $1, default) on conflict do nothing returning "id", "name", "age""#
    );
    let ids: InsertReturning<UserTable, (i32,)> = insert().returning_columns((users.id,));
    assert!(
        ids.to_sql()
            .0
            .ends_with(r#" on conflict do nothing returning "id""#)
    );
}

fn only_first_user<S: FromSet, D, I>(query: Update<UserTable, D, S>) -> Update<UserTable, D, S>
where
    UserTable: InScope<S, I>,
{
    query.where_(eq(users.id, 1))
}

// drizzle-orm/type-tests/pg/dynamic-constraints.ts:56, :58, :62 and :70
#[test]
fn a_helper_filters_an_update_with_and_without_from() {
    let rename = || only_first_user(update(users).set(users.name, "a"));
    let _: UpdateReturning<UserTable, WholeRows> = rename().returning();
    let _: UpdateReturning<UserTable, (i32,)> = rename().returning_columns((users.id,));
    assert_eq!(
        rename().to_sql().0,
        r#"update "dyn_users" set "name" = $1 where "dyn_users"."id" = $2"#
    );

    let from_pets: UpdateReturning<UserTable, (i32, Option<String>), (), (UserTable, PetTable)> =
        only_first_user(update(users).from(pets).set(users.name, "a"))
            .returning_columns((users.id, pets.name));
    assert_eq!(
        from_pets.to_sql().0,
        r#"update "dyn_users" set "name" = $1 from "dyn_pets" where "dyn_users"."id" = $2 returning "dyn_users"."id", "dyn_pets"."name""#
    );

    type PetsAndTags = (UserTable, PetTable, Option<TagTable>);
    let joined: UpdateReturning<UserTable, (i32, Option<i32>), (), PetsAndTags> = only_first_user(
        update(users)
            .from(pets)
            .left_join(tags, eq(tags.pet_id, pets.id))
            .set(users.name, "a"),
    )
    .returning_columns((users.id, tags.id));
    assert!(joined.to_sql().0.contains(
        r#" from "dyn_pets" left join "dyn_tags" on "dyn_tags"."pet_id" = "dyn_pets"."id" where "dyn_users"."id" = $2 "#
    ));
}

fn delete_first_user<D>(query: Delete<UserTable, D>) -> Delete<UserTable, D> {
    query.where_(eq(users.id, 1))
}

// drizzle-orm/type-tests/pg/dynamic-constraints.ts:75 and :77
#[test]
fn a_helper_filters_a_delete() {
    let whole_rows: DeleteReturning<UserTable, User> = delete_first_user(delete(users)).returning();
    assert_eq!(
        whole_rows.to_sql().0,
        r#"delete from "dyn_users" where "dyn_users"."id" = $1 returning "id", "name", "age""#
    );
    let _: DeleteReturning<UserTable, (i32,)> =
        delete_first_user(delete(users)).returning_columns((users.id,));
}

// drizzle-orm/type-tests/pg/insert.ts:188 and :199, update.ts:61 and :72,
// delete.ts:52 and :63
#[test]
fn a_helper_can_end_the_query_with_returning() {
    fn upsert<D>(query: Insert<UserTable, D>) -> InsertReturning<UserTable, User, D> {
        query
            .on_conflict_do_update(DoUpdate::target(users.id).set(users.name, "b"))
            .returning()
    }
    fn update_all<D>(query: Update<UserTable, D>) -> UpdateReturning<UserTable, WholeRows, D> {
        query.where_(sql!("true")).returning()
    }
    fn delete_all<D>(query: Delete<UserTable, D>) -> DeleteReturning<UserTable, User, D> {
        query.where_(sql!("true")).returning()
    }

    let row = PartialRow::new(users).set(users.name, "a");
    assert!(upsert(insert(users).values(&row)).to_sql().0.ends_with(
        r#" on conflict ("id") do update set "name" = $2 returning "id", "name", "age""#
    ));
    assert_eq!(
        update_all(update(users).set(users.name, "a")).to_sql().0,
        r#"update "dyn_users" set "name" = $1 where true returning "id", "name", "age""#
    );
    assert_eq!(
        delete_all(delete(users)).to_sql().0,
        r#"delete from "dyn_users" where true returning "id", "name", "age""#
    );
}

/// Defines one of Drizzle's aliases `friends` to `friends5`.
macro_rules! friend_alias {
    ($alias:ident, $name:literal) => {
        struct $alias;

        impl Alias for $alias {
            const NAME: &'static str = $name;
        }
    };
}

friend_alias!(Friends, "friends");
friend_alias!(Friends2, "friends2");
friend_alias!(Friends3, "friends3");
friend_alias!(Friends4, "friends4");
friend_alias!(Friends5, "friends5");

type UsersWithFriends = (
    UserTable,
    Option<UserTable<Friends>>,
    Option<UserTable<Friends2>>,
    Option<UserTable<Friends3>>,
    Option<UserTable<Friends4>>,
    Option<UserTable<Friends5>>,
);

// drizzle-orm/type-tests/pg/select.ts:1064 and :1094
#[test]
fn a_helper_adds_five_self_joins() {
    fn with_friends<D>(query: Select<UserTable, D>) -> Select<UsersWithFriends, D> {
        query
            .left_join(users.alias::<Friends>(), sql!("true"))
            .left_join(users.alias::<Friends2>(), sql!("true"))
            .left_join(users.alias::<Friends3>(), sql!("true"))
            .left_join(users.alias::<Friends4>(), sql!("true"))
            .left_join(users.alias::<Friends5>(), sql!("true"))
    }

    let (sql, _) = with_friends(select(()).from(users)).to_sql();
    assert!(sql.ends_with(
        r#" from "dyn_users" left join "dyn_users" "friends" on true left join "dyn_users" "friends2" on true left join "dyn_users" "friends3" on true left join "dyn_users" "friends4" on true left join "dyn_users" "friends5" on true"#
    ));
}

// drizzle-orm/type-tests/pg/select.ts:1113
#[test]
fn a_helper_adds_every_clause() {
    fn every_clause<D>(query: Select<UserTable, D>) -> Select<UserTable, D> {
        query
            .where_(gt(users.id, 0))
            .having(gt(count(), 1))
            .group_by(users.id)
            .order_by(users.id)
            .limit(1)
            .offset(1)
            .for_(RowLock::update())
    }

    assert_eq!(
        every_clause(select(()).from(users)).to_sql().0,
        r#"select "id", "name", "age" from "dyn_users" where "dyn_users"."id" > $1 group by "dyn_users"."id" having count(*) > $2 order by "dyn_users"."id" limit $3 offset $4 for update"#
    );
}

// drizzle-orm/type-tests/pg/select.ts:1135
#[test]
fn a_helper_paginates_any_query() {
    fn paginated<S: FromSet, D, C>(query: Select<S, D, C>, page: i64) -> Select<S, D, C> {
        query.limit(10).offset((page - 1) * 10)
    }

    let whole_rows: Select<UserTable> = paginated(select(()).from(users), 1);
    assert_eq!(whole_rows.to_sql().1, [Value::I64(10), Value::I64(0)]);
    let names = paginated(select((users.name,)).from(users), 3);
    assert_eq!(names.to_sql().1, [Value::I64(10), Value::I64(20)]);
}

// drizzle-orm/type-tests/pg/result-parity.ts:182
#[test]
fn clauses_repeat_in_any_order() {
    let query = select((users.id,))
        .from(users)
        .where_(eq(users.id, 1))
        .limit(1)
        .where_(gt(users.id, 0));
    assert_eq!(
        query.to_sql().0,
        r#"select "id" from "dyn_users" where (("dyn_users"."id" = $1) and ("dyn_users"."id" > $2)) limit $3"#
    );
}
