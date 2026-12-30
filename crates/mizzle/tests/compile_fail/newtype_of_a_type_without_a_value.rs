// Postgres has no unsigned `bigint`, so a `u64` id has no column type.
use mizzle::prelude::*;

#[derive(IntoValue, FromValue)]
struct OrderId(u64);

fn main() {}
