//! Business logic of an rct-shaped orders service, standing in for rct's
//! `orders-core` crate. Like it, this crate has no infra dependencies: no
//! tokio and no database driver. It still derives its table with
//! `mizzle`, which is driver-free.
//!
//! The service crate, `examples/rct-orders-service`, adds `mizzle-postgres`.
//! It implements the ports in [`app`] and creates the tables with migrations.

pub mod app;
pub mod domain;
