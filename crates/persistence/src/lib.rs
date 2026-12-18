//! Adaptador PostgreSQL. El llamador valida Auth antes de fijar identidad.
mod billing;
pub mod catalog;
pub mod live;
pub mod operator;
mod reservations;
pub mod sales;
mod stock;
pub mod tenancy;
mod transaction;
pub use tokio_postgres::{config::Host as PgHost, Client as PgClient, Config as PgConfig};
#[cfg(all(feature = "native", target_arch = "wasm32"))]
compile_error!("La feature native no se compila para Wasm; usar worker por separado");
#[cfg(all(feature = "worker", not(target_arch = "wasm32")))]
compile_error!("La feature worker requiere wasm32; usar native en pruebas host");
use tokio_postgres::{types::Type, Client, Transaction};
use uuid::Uuid;

pub async fn begin_identity(
    client: &mut Client,
    verified_user: Uuid,
) -> Result<Transaction<'_>, tokio_postgres::Error> {
    // Los conteos tras locks deben ver los commits anteriores, aun si cambia
    // el aislamiento predeterminado del servidor o de una conexión reutilizada.
    let tx = client
        .build_transaction()
        .isolation_level(tokio_postgres::IsolationLevel::ReadCommitted)
        .start()
        .await?;
    set_identity(&tx, verified_user).await?;
    Ok(tx)
}

async fn set_identity(
    tx: &Transaction<'_>,
    verified_user: Uuid,
) -> Result<(), tokio_postgres::Error> {
    let identity = verified_user.to_string();
    tx.query_typed(
        "SELECT set_config('liveventas.user_id',$1,true)",
        &[(&identity, Type::TEXT)],
    )
    .await?;
    Ok(())
}

#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub async fn connect_native(
    mut config: tokio_postgres::Config,
    ca_pem: &[u8],
) -> Result<Client, &'static str> {
    use rustls::pki_types::{pem::PemObject, CertificateDer};
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(CertificateDer::from_pem_slice(ca_pem).map_err(|_| "CA inválida")?)
        .map_err(|_| "CA no aceptada")?;
    let tls = rustls::ClientConfig::builder_with_provider(std::sync::Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|_| "Versiones TLS inválidas")?
    .with_root_certificates(roots)
    .with_no_client_auth();
    config.ssl_mode(tokio_postgres::config::SslMode::Require);
    let (client, connection) = config
        .connect(tokio_postgres_rustls::MakeRustlsConnect::new(tls))
        .await
        .map_err(|_| "Conexión PostgreSQL TLS nativa fallida")?;
    tokio::spawn(async move {
        let _ = connection.await;
    });
    Ok(client)
}

#[cfg(all(feature = "local-probe", target_arch = "wasm32"))]
pub async fn connect_local_binding(
    env: &worker::Env,
    ctx: &worker::Context,
) -> Result<Client, &'static str> {
    let db = env
        .hyperdrive("HYPERDRIVE")
        .map_err(|_| "Sin binding local")?;
    let socket = worker::Socket::builder()
        .connect(db.host(), db.port())
        .map_err(|_| "Socket local fallido")?;
    let mut config: tokio_postgres::Config = db
        .connection_string()
        .parse()
        .map_err(|_| "Config local inválida")?;
    // Solo adaptador de spike local: Wrangler aplica verify-full en el proxy.
    // No es un conector de producción ni una afirmación TLS sobre este tramo local.
    config.ssl_mode(tokio_postgres::config::SslMode::Disable);
    let (client, connection) = config
        .connect_raw(socket, tokio_postgres::NoTls)
        .await
        .map_err(|_| "Binding TLS de origen fallido")?;
    ctx.wait_until(async move {
        let _ = connection.await;
    });
    let ssl = client
        .query_typed(
            "SELECT ssl FROM pg_stat_ssl WHERE pid=pg_backend_pid()",
            &[],
        )
        .await
        .map_err(|_| "No se pudo comprobar SSL")?;
    if ssl.len() != 1 || !ssl[0].get::<_, bool>(0) {
        return Err("Origen sin TLS: se rechaza conexión");
    }
    Ok(client)
}

#[cfg(all(feature = "worker", target_arch = "wasm32"))]
pub async fn connect_worker_tls(
    mut config: tokio_postgres::Config,
    host: &str,
    port: u16,
    ctx: &worker::Context,
) -> Result<Client, &'static str> {
    let socket = worker::Socket::builder()
        .secure_transport(worker::SecureTransport::StartTls)
        .connect(host, port)
        .map_err(|_| "Socket TLS fallido")?;
    config.ssl_mode(tokio_postgres::config::SslMode::Require);
    let (client, connection) = config
        .connect_raw(socket, worker::postgres_tls::PassthroughTls)
        .await
        .map_err(|_| "Handshake PostgreSQL TLS fallido")?;
    ctx.wait_until(async move {
        let _ = connection.await;
    });
    let rows = client
        .query_typed(
            "SELECT ssl FROM pg_stat_ssl WHERE pid=pg_backend_pid()",
            &[],
        )
        .await
        .map_err(|_| "No se pudo verificar TLS PostgreSQL")?;
    if rows.len() != 1 || !rows[0].get::<_, bool>(0) {
        return Err("PostgreSQL sin TLS: conexión rechazada");
    }
    Ok(client)
}
