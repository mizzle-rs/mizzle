//! Mistakes with the driver's own types that must not compile, checked against
//! the compiler's output, as in `mizzle/tests/compile_fail.rs`. After a
//! deliberate change to an error, refresh the snapshots with
//! `TRYBUILD=overwrite cargo nextest run -p mizzle-postgres --test compile_fail`.

#[test]
fn driver_type_errors() {
    trybuild::TestCases::new().compile_fail("tests/compile_fail/*.rs");
}
