//! What each query returns when it runs, ported from Drizzle's type tests.
//! Nothing runs: a test passes when [`assert_returns`] compiles, as Drizzle's
//! `Expect<Equal<..>>` does.

mod unreachable_database;

use mizzle::prelude::*;
use mizzle::type_rules::{ListInScope, OneColumn};
use mizzle::{FromSet, Numeric, QueryError};
use unreachable_database::UnreachableDatabase;

#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod tables {
    use mizzle::{Numeric, Table, sql};

    // The fields of Drizzle's `users`, `cities` and `classes` that the ported
    // cases use (`type-tests/pg/tables.ts:77`).
    #[derive(Table)]
    #[table(name = "users_table", ident = users)]
    pub struct User {
        #[column(sql_type = "serial", primary_key)]
        id: i32,
        home_city: i32,
        current_city: Option<i32>,
        class: String,
        sub_class: Option<String>,
        text: Option<String>,
        age1: i32,
        array_col: Vec<String>,
    }

    #[derive(Table)]
    #[table(name = "cities_table", ident = cities)]
    pub struct City {
        id: i32,
        name: String,
        population: Option<i32>,
    }

    #[derive(Table)]
    #[table(name = "classes_table", ident = classes)]
    pub struct Class {
        id: i32,
        class: Option<String>,
        sub_class: String,
    }

    // The tables of `type-tests/pg/result-parity.ts:23`.
    #[derive(Table)]
    #[table(name = "users", ident = members)]
    pub struct Member {
        id: i32,
        name: String,
        email: Option<String>,
        city_id: Option<i32>,
    }

    #[derive(Table)]
    #[table(name = "posts")]
    pub struct Post {
        id: i32,
        author_id: i32,
        title: Option<String>,
    }

    #[derive(Table)]
    #[table(name = "tags")]
    pub struct Tag {
        id: i32,
        label: Option<String>,
    }

    #[derive(Table)]
    #[table(subquery, name = "sq", ident = upper_names)]
    pub struct UpperName {
        id: i32,
        upper: String,
    }

    #[derive(Table)]
    #[table(subquery, name = "named")]
    pub struct Named {
        id: i32,
        name: String,
    }

    // The views of `type-tests/pg/tables.ts:190`, `:276`, `:379` and `:399`.
    #[derive(Table)]
    #[table(view, name = "new_yorkers")]
    pub struct NewYorker {
        user_id: i32,
        city_id: Option<i32>,
    }

    #[derive(Table)]
    #[table(view, name = "new_yorkers", ident = materialized_new_yorkers)]
    pub struct MaterializedNewYorker {
        user_id: i32,
        city_id: Option<i32>,
    }

    #[derive(Table)]
    #[table(view, name = "new_yorkers_with_sq")]
    pub struct NewYorkerWithSubquery {
        id: i32,
        class: String,
        city_count: Option<i64>,
        last_city_id: Option<i32>,
    }

    #[derive(Table)]
    #[table(view, name = "new_yorkers_with_sq_mv")]
    pub struct MaterializedNewYorkerWithSubquery {
        id: i32,
        city_count: Option<i64>,
    }

    // The view of `type-tests/pg/select.ts:1247` and `:1284`, whose nested
    // fields are columns like the others.
    #[derive(Table)]
    #[table(view, name = "view")]
    pub struct JoinView {
        id: i32,
        name: String,
        age: i32,
        phone: Option<String>,
    }

    // The table of `type-tests/pg/tables.ts:513`.
    #[derive(Table)]
    #[table(name = "test", ident = decimals)]
    pub struct Decimal {
        #[column(default = sql!("10.2"))]
        col1: Numeric,
    }

    // `UserInterface` (`type-tests/pg/execute.ts:19`).
    #[derive(Table)]
    #[table(subquery, name = "user_interface")]
    pub struct UserInterface {
        id: i32,
        name: String,
    }
}

use tables::{
    City, Class, Decimal, JoinView, MaterializedNewYorker, MaterializedNewYorkerWithSubquery,
    Member, Named, NewYorker, NewYorkerWithSubquery, Post, Tag, UpperName, User, UserInterface,
    cities, classes, decimals, materialized_new_yorkers, members, named, new_yorkers,
    new_yorkers_with_sq, new_yorkers_with_sq_mv, posts, tags, upper_names, users, view,
};

const DB: &UnreachableDatabase = &UnreachableDatabase;

/// Compiles only when awaiting the query, or a select's `all()`, gives `T`.
fn assert_returns<T>(_query: impl IntoFuture<Output = Result<T, QueryError>>) {}

#[derive(Placeholders)]
struct ById {
    id: i32,
}

/// Drizzle's `alias(cities, 'city')`.
struct CityAlias;

impl Alias for CityAlias {
    const NAME: &'static str = "city";
}

struct Author;

impl Alias for Author {
    const NAME: &'static str = "author";
}

// drizzle-orm/type-tests/pg/select.ts:52, :64, :76 and :88
#[test]
fn whole_rows_of_each_join() {
    let city = cities.alias::<CityAlias>();
    let from_users = || DB.select(()).from(users);

    assert_returns::<Vec<(User, Option<City>)>>(
        from_users().left_join(city, eq(users.id, city.id)).all(),
    );
    assert_returns::<Vec<(Option<User>, City)>>(
        from_users().right_join(city, eq(users.id, city.id)).all(),
    );
    assert_returns::<Vec<(User, City)>>(from_users().inner_join(city, eq(users.id, city.id)).all());
    assert_returns::<Vec<(Option<User>, Option<City>)>>(
        from_users().full_join(city, eq(users.id, city.id)).all(),
    );
}

/// Drizzle's `alias(table, 'name')`, for the joins of many tables.
macro_rules! aliases {
    ($($alias:ident $name:literal),+) => {
        $(
            struct $alias;

            impl Alias for $alias {
                const NAME: &'static str = $name;
            }
        )+
    };
}

aliases!(
    HomeCity "homeCity",
    C "c",
    OtherClass "otherClass",
    AnotherClass "anotherClass",
    Friend "friend",
    CurrentCity "currentCity",
    Subscriber "subscriber",
    ClosestCity "closestCity",
    ClosestCity2 "closestCity2",
    ClosestCity3 "closestCity3",
    ClosestCity4 "closestCity4",
    ClosestCity5 "closestCity5",
    ClosestCity6 "closestCity6",
    ClosestCity7 "closestCity7"
);

// drizzle-orm/type-tests/pg/select.ts:554
#[test]
fn an_inner_join_of_ten_tables() {
    let home_city = cities.alias::<HomeCity>();
    let c = classes.alias::<C>();
    let other_class = classes.alias::<OtherClass>();
    let another_class = classes.alias::<AnotherClass>();
    let friend = users.alias::<Friend>();
    let current_city = cities.alias::<CurrentCity>();
    let subscriber = users.alias::<Subscriber>();
    let closest_city = cities.alias::<ClosestCity>();
    type Row = (
        (i32, Option<i32>),
        (i32,),
        City,
        Class,
        Class,
        Class,
        User,
        City,
        User,
        City,
    );
    let query = DB
        .select((
            (users.id, sql!(Option<i32>, "max({})", users.age1)),
            (cities.id,),
            home_city,
            c,
            other_class,
            another_class,
            friend,
            current_city,
            subscriber,
            closest_city,
        ))
        .from(users)
        .inner_join(cities, sql!("{} = {}", users.id, cities.id))
        .inner_join(home_city, sql!("{} = {}", users.home_city, home_city.id))
        .inner_join(c, sql!("{} = {}", c.id, users.class))
        .inner_join(other_class, sql!("{} = {}", c.id, other_class.id))
        .inner_join(
            another_class,
            sql!("{} = {}", users.class, another_class.id),
        )
        .inner_join(friend, sql!("{} = {}", users.id, friend.id))
        .inner_join(current_city, sql!("{} = {}", home_city.id, current_city.id))
        .inner_join(subscriber, sql!("{} = {}", users.class, subscriber.id))
        .inner_join(
            closest_city,
            sql!("{} = {}", users.current_city, closest_city.id),
        )
        .where_(and([sql!("{} > 0", users.age1), eq(cities.id, 1)]))
        .limit(1)
        .offset(1);
    assert_returns::<Vec<Row>>(query.all());
}

// drizzle-orm/type-tests/pg/select.ts:673
#[test]
fn a_left_join_of_sixteen_tables() {
    let home_city = cities.alias::<HomeCity>();
    let c = classes.alias::<C>();
    let other_class = classes.alias::<OtherClass>();
    let another_class = classes.alias::<AnotherClass>();
    let friend = users.alias::<Friend>();
    let current_city = cities.alias::<CurrentCity>();
    let subscriber = users.alias::<Subscriber>();
    let closest_city = cities.alias::<ClosestCity>();
    let closest_city2 = cities.alias::<ClosestCity2>();
    let closest_city3 = cities.alias::<ClosestCity3>();
    let closest_city4 = cities.alias::<ClosestCity4>();
    let closest_city5 = cities.alias::<ClosestCity5>();
    let closest_city6 = cities.alias::<ClosestCity6>();
    let closest_city7 = cities.alias::<ClosestCity7>();
    type Row = (
        (i32, Option<i32>),
        Option<(i32,)>,
        Option<City>,
        Option<Class>,
        Option<Class>,
        Option<Class>,
        Option<User>,
        Option<City>,
        Option<User>,
        Option<City>,
        Option<City>,
        Option<City>,
        Option<City>,
        Option<City>,
        Option<City>,
        Option<City>,
    );
    let query = DB
        .select((
            (users.id, sql!(Option<i32>, "max({})", users.age1)),
            (cities.id,),
            home_city,
            c,
            other_class,
            another_class,
            friend,
            current_city,
            subscriber,
            closest_city,
            closest_city2,
            closest_city3,
            closest_city4,
            closest_city5,
            closest_city6,
            closest_city7,
        ))
        .from(users)
        .left_join(cities, sql!("{} = {}", users.id, cities.id))
        .left_join(home_city, sql!("{} = {}", users.home_city, home_city.id))
        .left_join(c, sql!("{} = {}", c.id, users.class))
        .left_join(other_class, sql!("{} = {}", c.id, other_class.id))
        .left_join(
            another_class,
            sql!("{} = {}", users.class, another_class.id),
        )
        .left_join(friend, sql!("{} = {}", users.id, friend.id))
        .left_join(current_city, sql!("{} = {}", home_city.id, current_city.id))
        .left_join(subscriber, sql!("{} = {}", users.class, subscriber.id))
        .left_join(
            closest_city,
            sql!("{} = {}", users.current_city, closest_city.id),
        )
        .left_join(
            closest_city2,
            sql!("{} = {}", users.current_city, closest_city.id),
        )
        .left_join(
            closest_city3,
            sql!("{} = {}", users.current_city, closest_city.id),
        )
        .left_join(
            closest_city4,
            sql!("{} = {}", users.current_city, closest_city.id),
        )
        .left_join(
            closest_city5,
            sql!("{} = {}", users.current_city, closest_city.id),
        )
        .left_join(
            closest_city6,
            sql!("{} = {}", users.current_city, closest_city.id),
        )
        .left_join(
            closest_city7,
            sql!("{} = {}", users.current_city, closest_city.id),
        )
        .where_(and([sql!("{} > 0", users.age1), eq(cities.id, 1)]))
        .limit(1)
        .offset(1);
    assert_returns::<Vec<Row>>(query.all());
}

// drizzle-orm/type-tests/pg/result-parity.ts:56 and :172
#[test]
fn whole_rows_of_one_table() {
    assert_returns::<Vec<Member>>(DB.select(()).from(members).all());
    assert_returns::<Vec<Member>>(
        DB.select(())
            .from(members)
            .where_(eq(members.id, 1))
            .for_(RowLock::update().skip_locked())
            .all(),
    );
}

// drizzle-orm/type-tests/pg/result-parity.ts:74
#[test]
fn a_group_and_a_typed_sql_expression() {
    assert_returns::<Vec<(i32, (String, Option<String>), i64)>>(
        DB.select((
            members.id,
            (members.name, members.email),
            sql!(i64, "count(*)"),
        ))
        .from(members)
        .all(),
    );
}

// drizzle-orm/type-tests/pg/result-parity.ts:89
#[test]
fn left_then_inner_join() {
    assert_returns::<Vec<(Member, Option<Post>, Tag)>>(
        DB.select(())
            .from(members)
            .left_join(posts, eq(posts.author_id, members.id))
            .inner_join(tags, eq(tags.id, posts.id))
            .all(),
    );
}

// drizzle-orm/type-tests/pg/result-parity.ts:98 and :107
#[test]
fn right_and_full_join() {
    assert_returns::<Vec<(Option<Member>, Post)>>(
        DB.select(())
            .from(members)
            .right_join(posts, eq(posts.author_id, members.id))
            .all(),
    );
    assert_returns::<Vec<(Option<Member>, Option<Post>)>>(
        DB.select(())
            .from(members)
            .full_join(posts, eq(posts.author_id, members.id))
            .all(),
    );
}

// drizzle-orm/type-tests/pg/result-parity.ts:131
#[test]
fn a_group_of_a_left_joined_table() {
    assert_returns::<Vec<(String, Option<(i32, Option<String>)>)>>(
        DB.select((members.name, (posts.id, posts.title)))
            .from(members)
            .left_join(posts, eq(posts.author_id, members.id))
            .all(),
    );
}

// drizzle-orm/type-tests/pg/result-parity.ts:212
#[test]
fn whole_rows_of_a_subquery() {
    let sq = select((members.id, sql!(String, "upper({})", members.name)))
        .from(members)
        .as_(upper_names);
    assert_returns::<Vec<UpperName>>(DB.select(()).from(sq).all());
}

// drizzle-orm/type-tests/pg/result-parity.ts:222 and :233
#[test]
fn whole_rows_of_a_cte_and_a_cte_joined_to_a_table() {
    let names = || {
        select((members.id, members.name))
            .from(members)
            .as_cte(named)
    };
    assert_returns::<Vec<Named>>(DB.with([names()]).select(()).from(cte(named)).all());
    assert_returns::<Vec<(String, Option<String>)>>(
        DB.with([names()])
            .select((named.name, posts.title))
            .from(cte(named))
            .left_join(posts, eq(posts.author_id, named.id))
            .all(),
    );
}

// drizzle-orm/type-tests/pg/select.ts:933, :946, :958 and :971. In `:971`
// Drizzle lists a column of another view with the same name, which does not
// compile here.
#[test]
fn rows_and_columns_of_a_view() {
    assert_returns::<Vec<NewYorker>>(DB.select(()).from(new_yorkers).all());
    assert_returns::<Vec<(i32,)>>(DB.select((new_yorkers.user_id,)).from(new_yorkers).all());
    assert_returns::<Vec<MaterializedNewYorker>>(
        DB.select(()).from(materialized_new_yorkers).all(),
    );
    assert_returns::<Vec<(i32,)>>(
        DB.select((materialized_new_yorkers.user_id,))
            .from(materialized_new_yorkers)
            .all(),
    );
}

// drizzle-orm/type-tests/pg/select.ts:983, :994, :995, :1000, :1012, :1021 and
// :1022
#[test]
fn rows_and_columns_of_a_view_with_subqueries() {
    assert_returns::<Vec<NewYorkerWithSubquery>>(DB.select(()).from(new_yorkers_with_sq).all());
    assert_returns::<Vec<(Option<i64>,)>>(
        DB.select((new_yorkers_with_sq.city_count,))
            .from(new_yorkers_with_sq)
            .all(),
    );
    assert_returns::<Vec<MaterializedNewYorkerWithSubquery>>(
        DB.select(()).from(new_yorkers_with_sq_mv).all(),
    );
}

// drizzle-orm/type-tests/pg/select.ts:1258, :1267, :1268, :1295, :1304 and
// :1305. Drizzle nests the rows by the keys of the view. Here the struct is
// flat, and a list can nest its columns.
#[test]
fn nested_columns_of_a_view() {
    assert_returns::<Vec<JoinView>>(DB.select(()).from(view).all());
    assert_returns::<Vec<((i32, String), i32, (Option<String>,))>>(
        DB.select(((view.id, view.name), view.age, (view.phone,)))
            .from(view)
            .all(),
    );
}

/// The row that Drizzle's insert cases write.
fn new_user() -> PartialRow<tables::UserTable> {
    PartialRow::new(users)
        .set(users.home_city, 1)
        .set(users.class, "A")
        .set(users.age1, 1)
}

// drizzle-orm/type-tests/pg/tables.ts:117, :119 and :516
// Drizzle infers a row type for selects and one for inserts. Here both are the
// struct.
#[test]
fn the_struct_is_the_row_of_a_select_and_of_an_insert() {
    assert_returns::<Vec<User>>(DB.select(()).from(users).all());
    let _insert = |user: &User| assert_returns::<u64>(DB.insert(users).values(user));

    assert_returns::<Vec<Decimal>>(DB.select(()).from(decimals).all());
    assert_returns::<Vec<(Numeric,)>>(DB.select((decimals.col1,)).from(decimals).all());
}

// drizzle-orm/type-tests/pg/insert.ts:21, :43, :68, :98 and :145
// Drizzle gives `QueryResult<never>` without `returning`: here it is the
// number of rows.
#[test]
fn insert_returns_a_count_or_the_returned_rows() {
    assert_returns::<u64>(DB.insert(users).values(&new_user()));

    let sql_values = new_user()
        .set(users.home_city, sql!("123"))
        .set(users.age1, sql!("2 + 2"));
    let insert_sql = || DB.insert(users).values(&sql_values);
    assert_returns::<u64>(insert_sql());

    assert_returns::<Vec<User>>(DB.insert(users).values(&new_user()).returning());
    assert_returns::<Vec<(i32, i32, Option<String>)>>(
        DB.insert(users).values(&new_user()).returning_columns((
            users.id,
            users.home_city,
            users.sub_class,
        )),
    );
    assert_returns::<Vec<(i32, i32, Option<String>, String)>>(insert_sql().returning_columns((
        users.id,
        users.home_city,
        sql!("lower({})", users.sub_class),
        sql!(String, "lower({})", users.class),
    )));
}

// drizzle-orm/type-tests/pg/result-parity.ts:275, :292 and :301
#[test]
fn insert_with_on_conflict_returns_the_returned_rows() {
    let row = PartialRow::new(members)
        .set(members.id, 1)
        .set(members.name, "a");
    let insert = || DB.insert(members).values(&row);

    assert_returns::<Vec<(i32,)>>(insert().returning_columns((members.id,)));
    assert_returns::<Vec<Member>>(
        insert()
            .on_conflict_do_nothing(DoNothing::any())
            .returning(),
    );
    assert_returns::<Vec<(String,)>>(
        insert()
            .on_conflict_do_update(DoUpdate::target(members.id).set(members.name, "b"))
            .returning_columns((members.name,)),
    );
}

// drizzle-orm/type-tests/pg/result-parity.ts:284 and insert.ts:483
#[test]
fn insert_select_returns_a_count_or_the_returned_rows() {
    let copy = || {
        let query = DB.select((members.id, members.name)).from(members);
        DB.insert(tags).columns((tags.id, tags.label)).select(query)
    };
    assert_returns::<u64>(copy());
    assert_returns::<Vec<Tag>>(copy().returning());

    assert_returns::<Vec<Tag>>(DB.insert(tags).select(DB.select(()).from(tags)).returning());
}

// drizzle-orm/type-tests/pg/insert.ts:429, :436, :443, :462 and :470
// The column list does not change what `returning` returns.
#[test]
fn insert_with_a_column_list_returns_a_count_or_the_returned_rows() {
    let insert = || {
        DB.insert(users)
            .columns((users.home_city, users.class, users.age1, users.array_col))
            .values([(1, "A", 1, vec![String::new()])])
    };
    assert_returns::<u64>(insert());
    assert_returns::<Vec<User>>(insert().returning());
    assert_returns::<Vec<(i32, i32, Option<String>)>>(insert().returning_columns((
        users.id,
        users.home_city,
        users.sub_class,
    )));

    let skip_conflicts = |query: Insert<_, _>| query.on_conflict_do_nothing(DoNothing::any());
    assert_returns::<Vec<User>>(skip_conflicts(insert()).returning());
}

// drizzle-orm/type-tests/pg/update.ts:17 and :38
#[test]
fn update_returns_a_count_or_the_returned_rows() {
    let update = || {
        DB.update(users)
            .set(users.text, Some("John".to_owned()))
            .set(users.age1, 30)
            .where_(eq(users.id, 1))
    };
    assert_returns::<u64>(update());
    assert_returns::<Vec<(Option<String>,)>>(update().returning_columns((users.text,)));
}

// drizzle-orm/type-tests/pg/result-parity.ts:314
#[test]
fn update_from_returns_options_for_a_left_joined_table() {
    assert_returns::<Vec<(i32, i32, Option<i32>)>>(
        DB.update(members)
            .from(posts)
            .left_join(tags, eq(tags.id, posts.id))
            .set(members.name, "b")
            .where_(eq(posts.author_id, members.id))
            .returning_columns((members.id, posts.id, tags.id)),
    );
}

// drizzle-orm/type-tests/pg/delete.ts:11, :18, :25, :35 and
// result-parity.ts:322
#[test]
fn delete_returns_a_count_or_the_returned_rows() {
    assert_returns::<u64>(DB.delete(users));
    assert_returns::<u64>(DB.delete(users).where_(eq(users.id, 1)));
    assert_returns::<Vec<User>>(DB.delete(users).returning());
    assert_returns::<Vec<(i32, i32)>>(
        DB.delete(users)
            .returning_columns((users.id, users.home_city)),
    );
    assert_returns::<Vec<(i32,)>>(
        DB.delete(members)
            .where_(eq(members.id, 1))
            .returning_columns((members.id,)),
    );
}

// drizzle-orm/type-tests/pg/insert.ts:34, :56, :82, :122, :171 and :454,
// update.ts:27 and :51, delete.ts:15, :22, :29 and :42, result-parity.ts:375
#[test]
fn a_prepared_query_returns_what_the_query_returns() {
    let new_user = new_user();
    let insert = || DB.insert(users).values(&new_user);
    assert_returns::<u64>(insert().prepare().execute(DB, ()));
    assert_returns::<Vec<User>>(insert().returning().prepare().execute(DB, ()));
    let some_columns = (users.id, users.home_city, users.sub_class);
    assert_returns::<Vec<(i32, i32, Option<String>)>>(
        insert()
            .returning_columns(some_columns)
            .prepare()
            .execute(DB, ()),
    );
    let columns_and_sql = (
        users.id,
        users.home_city,
        sql!(Option<String>, "lower({})", users.sub_class),
        sql!(String, "lower({})", users.class),
    );
    assert_returns::<Vec<(i32, i32, Option<String>, String)>>(
        insert()
            .returning_columns(columns_and_sql)
            .prepare()
            .execute(DB, ()),
    );
    let listed = DB
        .insert(users)
        .columns((users.home_city, users.class, users.age1, users.array_col))
        .values([(1, "A", 1, vec![String::new()])]);
    assert_returns::<Vec<User>>(listed.returning().prepare().execute(DB, ()));

    let update = || DB.update(users).set(users.age1, 30).where_(eq(users.id, 1));
    assert_returns::<u64>(update().prepare().execute(DB, ()));
    let update_text = update().returning_columns((users.text,));
    assert_returns::<Vec<(Option<String>,)>>(update_text.prepare().execute(DB, ()));

    let delete = || DB.delete(users).where_(eq(users.id, 1));
    assert_returns::<u64>(DB.delete(users).prepare().execute(DB, ()));
    assert_returns::<u64>(delete().prepare().execute(DB, ()));
    assert_returns::<Vec<User>>(delete().returning().prepare().execute(DB, ()));
    let delete_ids = delete().returning_columns((users.id, users.home_city));
    assert_returns::<Vec<(i32, i32)>>(delete_ids.prepare().execute(DB, ()));

    let by_id = DB
        .select(())
        .from(members)
        .where_(eq(members.id, ById::placeholders().id))
        .prepare();
    assert_returns::<Vec<Member>>(by_id.execute(DB, ById { id: 1 }));
    assert_returns::<Member>(by_id.one(DB, ById { id: 1 }));
    assert_returns::<Option<Member>>(by_id.optional(DB, ById { id: 1 }));
}

// drizzle-orm/type-tests/pg/count.ts:39 and :51
#[test]
fn an_embedded_count_is_never_an_option() {
    assert_returns::<Vec<(i32, Option<String>, i64)>>(
        DB.select((
            posts.id,
            posts.title,
            DB.count(posts).as_value().as_("count1"),
        ))
        .from(posts)
        .all(),
    );
    let filtered = DB.count(posts).where_(and([
        gt(posts.id, 1),
        ne(posts.title, Some("forbidden".to_owned())),
    ]));
    assert_returns::<Vec<(i32, Option<String>, i64)>>(
        DB.select((posts.id, posts.title, filtered.as_value().as_("count1")))
            .from(posts)
            .all(),
    );
}

// drizzle-orm/type-tests/pg/subquery.ts:112 and :118
#[test]
fn a_subquery_as_a_value_is_an_option() {
    let post_count = DB
        .select((count(),))
        .from(posts)
        .correlated_with(members)
        .where_(eq(posts.author_id, members.id));
    assert_returns::<Vec<(Option<i64>,)>>(
        DB.select((post_count.as_value().as_("count"),))
            .from(members)
            .all(),
    );

    let author_name = DB
        .select((members.name,))
        .from(members)
        .correlated_with(posts)
        .where_(eq(members.id, posts.author_id));
    assert_returns::<Vec<(Option<String>,)>>(
        DB.select((author_name.as_value().as_("name"),))
            .from(posts)
            .all(),
    );
}

// drizzle-orm/type-tests/pg/result-parity.ts:338
#[test]
fn a_list_of_rows_in_each_row() {
    assert_returns::<Vec<((i32, String), Vec<(Option<String>,)>)>>(
        DB.select((members.id, members.name))
            .from(members)
            .with_many(
                select((posts.title,)).from(posts),
                eq(posts.author_id, members.id),
            )
            .all(),
    );
}

// drizzle-orm/type-tests/pg/rqb-known-keys.ts:34
#[test]
fn a_list_whose_rows_have_a_related_row() {
    let author = members.alias::<Author>();
    let posts_with_author = select((posts.title, author))
        .from(posts)
        .left_join(author, eq(author.id, posts.author_id))
        .where_(eq(posts.id, 1));
    assert_returns::<Vec<((i32,), Vec<(Option<String>, Option<Member>)>)>>(
        DB.select((members.id,))
            .from(members)
            .where_(eq(members.name, "x"))
            .with_many(posts_with_author, eq(posts.author_id, members.id))
            .order_by(members.id)
            .limit(1)
            .all(),
    );
}

// drizzle-orm/type-tests/pg/result-parity.ts:347, and rqb-known-keys.ts:41 without
// the type of its JSON column `meta`
#[test]
fn the_first_row_with_a_related_row_is_an_option_of_an_option() {
    let with_author = eq(members.id, posts.author_id);
    assert_returns::<Option<(i32, Option<(String,)>)>>(
        DB.select((posts.id, (members.name,)))
            .from(posts)
            .left_join(members, with_author.clone())
            .limit(1)
            .optional(),
    );
    assert_returns::<Option<(Post, Option<(String,)>)>>(
        DB.select((posts, (members.name,)))
            .from(posts)
            .left_join(members, with_author)
            .limit(1)
            .optional(),
    );
}

// drizzle-orm/type-tests/pg/result-parity.ts:366
#[test]
fn an_expression_beside_a_column_with_every_clause() {
    assert_returns::<Vec<(i32, String)>>(
        DB.select((
            members.id,
            sql!(String, "upper({})", members.name).as_("upper"),
        ))
        .from(members)
        .where_(gt(members.id, 0))
        .order_by(desc(members.id))
        .limit(10)
        .all(),
    );
}

// drizzle-orm/type-tests/pg/subquery.ts:154 and :160
#[test]
fn a_function_lists_the_value_of_any_query() {
    async fn id_and_value<S, D, C, I, V>(
        query: Select<S, D, C>,
    ) -> Result<Vec<(i32, V)>, QueryError>
    where
        S: FromSet<Outer = ()>,
        C: ListInScope<S, I, Rows: OneColumn<Value = V>>,
        V: FromValue + Send,
    {
        DB.select((members.id, query.as_value().as_("scalar_sq")))
            .from(members)
            .all()
            .await
    }
    let member_ids = || DB.select((members.id,)).from(members);

    assert_returns::<Vec<(i32, Option<i32>)>>(
        DB.select((members.id, member_ids().as_value().as_("scalar_sq")))
            .from(members)
            .all(),
    );
    assert_returns::<Vec<(i32, Option<i32>)>>(id_and_value(member_ids()));
}

// drizzle-orm/type-tests/pg/execute.ts:34, :37, :40, :46 and :61. Drizzle's
// `execute<never>` is a query awaited without `rows`.
#[test]
fn an_executed_query_returns_the_rows_it_names() {
    let query = || DB.execute(sql!("select 1 as id, 'a' as name"));

    assert_returns::<Vec<UserInterface>>(query().rows::<UserInterface>());
    assert_returns::<Vec<(i32, String)>>(query().rows::<(i32, String)>());
    assert_returns::<u64>(DB.execute(sql!("insert into t values (1)")));
}

// drizzle-orm/type-tests/pg/other.ts:16
#[test]
fn an_executed_query_takes_tables_columns_and_conditions() {
    let raw_query = DB.execute(sql!(
        "select {}, {} from {} where {} and {}",
        users.id,
        users.class,
        users,
        in_array(users.id, [1, 2, 3]),
        eq(users.class, "A")
    ));

    assert_returns::<Vec<(i32, String)>>(raw_query.rows::<(i32, String)>());
}

// drizzle-orm/type-tests/pg/select.ts:476. Left out: the fields that a JavaScript
// function or a union type reads, `in_array` and `exists` of a `sql!` (#84), and
// `like` on a number (#47).
#[test]
fn every_operator_in_one_condition() {
    let age = 1;
    let ids = || DB.select((users.id,)).from(users);
    let arrays = || DB.select((users.array_col,)).from(users);

    assert_returns::<Vec<(i32, bool, f64, i32, String, i32, i32)>>(
        DB.select((
            sql!(i32, "{} + 1", users.id),
            sql!(bool, "true"),
            sql!(f64, "random()"),
            sql!(i32, "{} + {}", users.age1, age),
            sql!(String, "lower({})", users.class),
            sql!(i32, "length({})", users.class),
            sql!(i32, "count(*)::int"),
        ))
        .from(users)
        .where_(and([
            eq(users.id, 1),
            ne(users.id, 1),
            or([eq(users.id, 1), ne(users.id, 1)]),
            not(eq(users.id, 1)),
            gt(users.id, 1),
            gte(users.id, 1),
            lt(users.id, 1),
            lte(users.id, 1),
            in_array(users.id, [1, 2, 3]),
            in_array(users.id, ids()),
            not_in_array(users.id, [1, 2, 3]),
            not_in_array(users.id, ids()),
            is_null(users.sub_class),
            is_not_null(users.id),
            exists(ids()),
            not_exists(ids()),
            between(users.id, 1, 2),
            not_between(users.id, 1, 2),
            like(users.class, "%1%"),
            not_like(users.class, "%1%"),
            ilike(users.class, "%1%"),
            not_ilike(users.class, "%1%"),
            array_contains(users.array_col, ["abc"]),
            array_contains(users.array_col, arrays()),
            array_contains(users.array_col, sql!("(select array_col from {})", users)),
            array_contained(users.array_col, ["abc"]),
            array_contained(users.array_col, arrays()),
            array_contained(users.array_col, sql!("(select array_col from {})", users)),
            array_overlaps(users.array_col, ["abc"]),
            array_overlaps(users.array_col, arrays()),
            array_overlaps(users.array_col, sql!("(select array_col from {})", users)),
        ]))
        .all(),
    );
}
