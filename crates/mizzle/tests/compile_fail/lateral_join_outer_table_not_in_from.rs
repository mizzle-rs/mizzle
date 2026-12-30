// A lateral subquery uses the columns of `cities`, which is joined after it.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

#[derive(Table)]
#[table(name = "cities")]
struct City {
    id: i32,
}

#[derive(Table)]
#[table(name = "posts")]
struct Post {
    id: i32,
    city_id: i32,
}

#[derive(Table)]
#[table(subquery, name = "city_posts")]
struct CityPost {
    id: i32,
}

fn main() {
    let posts_of_city = select((posts.id,))
        .from(posts)
        .correlated_with(cities)
        .where_(eq(posts.city_id, cities.id));
    let _ = select(())
        .from(users)
        .cross_join_lateral(posts_of_city.as_(city_posts))
        .cross_join(cities);
}
