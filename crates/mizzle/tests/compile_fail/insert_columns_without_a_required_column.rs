// drizzle-orm/type-tests/pg/insert.ts:328 and :418, and with the same SQL :270
// A column needs a value when it is not an `Option` and has no default.
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users_table", ident = users)]
struct User {
    #[column(sql_type = "serial", primary_key)]
    id: i32,
    home_city: i32,
    class: String,
    age1: i32,
}

#[derive(Table)]
#[table(name = "users1")]
struct User1 {
    #[column(sql_type = "serial", primary_key)]
    id: i32,
    name: String,
    #[column(default = false)]
    admin: bool,
}

#[derive(Table)]
#[table(name = "invoices")]
struct Invoice {
    #[column(generated_always_as_identity)]
    id: i32,
    customer: String,
}

fn main() {
    let _ = insert(users).columns((users.home_city, users.class));

    let admins = select((users1.admin,)).from(users1);
    let _ = insert(users1).columns((users1.admin,)).select(admins);

    let _ = insert(invoices)
        .overriding_system_value()
        .columns((invoices.id,));
}
