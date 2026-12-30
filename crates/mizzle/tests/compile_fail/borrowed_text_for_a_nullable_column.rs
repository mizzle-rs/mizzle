use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    nick: Option<String>,
}

fn main() {
    let _ = select(()).from(users).where_(eq(users.nick, Some("Jo")));
    let _ = update(users).set(users.nick, Some("Jo"));
}
