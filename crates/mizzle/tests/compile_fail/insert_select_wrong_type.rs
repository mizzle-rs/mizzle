// Each column of the query has the type of the column that it fills. A column
// that can be null does not fill one that cannot.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users1")]
struct User1 {
    name: String,
}

#[derive(Table)]
#[table(name = "users2")]
struct User2 {
    id: i32,
    nickname: Option<String>,
}

fn main() {
    let ids = select((users2.id,)).from(users2);
    let _ = insert(users1).columns((users1.name,)).select(ids);

    let nicknames = select((users2.nickname,)).from(users2);
    let _ = insert(users1).columns((users1.name,)).select(nicknames);
}
