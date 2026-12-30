// Drizzle takes a bare `sql` in FROM. Here a table value has to name it and its
// columns: `sql!(..).as_table(number)`.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

fn main() {
    let _ = select(()).from(sql!("generate_series(1, 3) as number"));
    let _ = select(())
        .from(users)
        .cross_join(sql!("generate_series(1, 3) as number"));
    let _ = select(())
        .from(users)
        .cross_join_lateral(sql!("generate_series(1, 3) as number"));
}
