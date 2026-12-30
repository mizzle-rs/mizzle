//! Connects over TLS with rustls, and checks that the server is the right one.
//! Run it with `mise run db:up` and `cargo run -p tls`.
//!
//! It reads two variables, which `mise.toml` sets for the test Postgres:
//! `TLS_DATABASE_URL`, and `TLS_ROOT_CERTIFICATE`, the path of a PEM file with
//! the certificates that may sign the server's one. A hosted Postgres has such a
//! file to download.

use std::error::Error;
use std::sync::Arc;

use mizzle::prelude::*;
use mizzle_postgres::Database;
use mizzle_postgres::deadpool_postgres::{Manager, Pool};
use mizzle_postgres::tokio_postgres::Config;
use mizzle_postgres::tokio_postgres::config::SslMode;
use rustls::crypto::aws_lc_rs;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;
use rustls::{ClientConfig, RootCertStore};
use tokio_postgres_rustls::MakeRustlsConnect;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    let mut config: Config = std::env::var("TLS_DATABASE_URL")?.parse()?;
    // By default, a server without TLS gets a connection that is not encrypted.
    config.ssl_mode(SslMode::Require);

    let tls = tls_connector(&std::env::var("TLS_ROOT_CERTIFICATE")?)?;
    let db = Database::new(Pool::builder(Manager::new(config, tls)).build()?);

    let (version,): (Option<String>,) = db
        .execute(sql!(
            "select version from pg_stat_ssl where pid = pg_backend_pid()"
        ))
        .rows()
        .one()
        .await?;
    println!("connected with {}", version.as_deref().unwrap_or("no TLS"));
    Ok(())
}

/// Accepts a server only when a certificate in the file `root_certificates`
/// signed its certificate, and the certificate is for the host in the URL.
fn tls_connector(root_certificates: &str) -> Result<MakeRustlsConnect, Box<dyn Error>> {
    let mut trusted = RootCertStore::empty();
    for certificate in CertificateDer::pem_file_iter(root_certificates)? {
        trusted.add(certificate?)?;
    }
    let config = ClientConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()?
        .with_root_certificates(trusted)
        .with_no_client_auth();
    Ok(MakeRustlsConnect::new(config))
}
