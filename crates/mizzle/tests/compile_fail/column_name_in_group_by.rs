// `group by "name"` reads the column `name` of the table, not the selected
// expression of that name, so a name given with `as_` is not a group key.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    name: String,
}

fn main() {
    let name = sql!(String, "upper({})", users.name).as_("name");
    let _ = select(()).from(users).group_by(name);
}
