// drizzle-orm/type-tests/pg/tables.ts:886, :895, :910 and :913: a member of the
// enum has no text label. In Rust that is a variant with fields.
use mizzle::prelude::*;

#[derive(IntoValue, FromValue)]
enum Role {
    Admin,
    Custom(String),
}

fn main() {}
