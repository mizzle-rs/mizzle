//! Runs the program against the test Postgres with TLS on, and checks which
//! servers it refuses. Needs `mise run db:up` and the variables of `mise.toml`.

#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "test setup fails the test loudly"
)]

use std::process::{Command, Output};

fn variable(name: &str) -> String {
    std::env::var(name)
        .unwrap_or_else(|_| panic!("{name} is set in mise.toml: run tests through `mise run test`"))
}

fn run_example(database_url: &str, root_certificate: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tls"))
        .env("TLS_DATABASE_URL", database_url)
        .env("TLS_ROOT_CERTIFICATE", root_certificate)
        .output()
        .unwrap()
}

#[track_caller]
fn assert_refused(output: &Output, reason: &str) {
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "it connected: {output:?}");
    assert!(error.contains(reason), "{error}");
}

#[test]
fn connects_over_tls() {
    let output = run_example(
        &variable("TLS_DATABASE_URL"),
        &variable("TLS_ROOT_CERTIFICATE"),
    );

    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "connected with TLSv1.3\n"
    );
}

#[test]
fn refuses_a_certificate_that_the_trusted_root_did_not_sign() {
    let other_root = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/test-certificates/other-root.crt"
    );

    let output = run_example(&variable("TLS_DATABASE_URL"), other_root);

    assert_refused(&output, "UnknownIssuer");
}

#[test]
fn refuses_a_certificate_for_another_host_name() {
    // The certificate is for `localhost`.
    let url = variable("TLS_DATABASE_URL").replace("localhost", "127.0.0.1");

    let output = run_example(&url, &variable("TLS_ROOT_CERTIFICATE"));

    assert_refused(&output, "NotValidForName");
}

#[test]
fn refuses_a_server_without_tls() {
    let output = run_example(&variable("DATABASE_URL"), &variable("TLS_ROOT_CERTIFICATE"));

    assert_refused(&output, "server does not support TLS");
}
