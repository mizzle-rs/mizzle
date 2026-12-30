// `returning_columns` takes a flat list, like Drizzle's `returning`
// (`SelectedFieldsFlat`): a group in it does not compile.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

fn main() {
    let _ = insert(users)
        .values(&User { id: 1 })
        .returning_columns((users.id, (users.id,)));
}
