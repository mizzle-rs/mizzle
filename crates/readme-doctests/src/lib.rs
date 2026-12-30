//! Compiles the code of the README as doctests. This is a crate of its own that is not
//! published, because a published package does not have the README at this path.

#[cfg(doctest)]
#[doc = include_str!("../../../README.md")]
struct Readme;
