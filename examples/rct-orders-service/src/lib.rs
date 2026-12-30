//! The Postgres side of an rct-shaped orders service, standing in for rct's
//! `orders-service` crate. The business logic is in the crate `rct_orders`.
//!
//! - [`schema`]: the tables, as the migrations create them.
//! - [`postgres`]: the ports of `rct_orders::app` on Postgres.
//! - `main.rs` runs the migrations at startup.
//! - `examples/migrations.rs` writes a new migration after a table changed.
//! - `migrations/` is written by that example.

pub mod postgres;
pub mod schema;

/// Compiles the code of the README as doctests. It is here, because this crate is not published:
/// a package does not have the file at this path.
#[cfg(doctest)]
#[doc = include_str!("../../../README.md")]
struct Readme;
