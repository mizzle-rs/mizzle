//! Compile-time query rules (spec, fixed point 3), checked against the
//! compiler's own output. Each case in `compile_fail/` must fail to build
//! with the error in its `.stderr` snapshot.
//!
//! The snapshots are taken with every optional feature on, as `mise run test`
//! runs, because the features add types to rustc's lists of impls. After a
//! deliberate change to an error, refresh them with
//! `TRYBUILD=overwrite cargo nextest run -p mizzle --all-features --test compile_fail`.

#[test]
fn query_type_errors() {
    let cases = trybuild::TestCases::new();
    cases.compile_fail("tests/compile_fail/*.rs");
    // A passing case also makes trybuild run `cargo build`. With `cargo check`
    // the name check of the joins, a `const` block, never runs.
    cases.pass("tests/compile_pass/*.rs");
}
