//! PoC técnico. El adaptador PostgreSQL se compila, pero no se invoca por HTTP.
#![cfg(feature = "worker")]
use worker::{event, Context, Env, Headers, Request, Response, Result};

#[event(fetch)]
pub async fn fetch(req: Request, _env: Env, _ctx: Context) -> Result<Response> {
    let headers = Headers::new();
    headers.set("Content-Type", "application/json; charset=utf-8")?;
    headers.set("Cache-Control", "no-store")?;
    let response = if req.path() == "/v1/health" && req.method() == worker::Method::Get {
        Response::ok(r#"{"status":"compile-spike"}"#)?
    } else {
        Response::ok(r#"{"code":"NOT_FOUND","message":"PoC técnico sin funciones de negocio"}"#)?
            .with_status(404)
    };
    Ok(response.with_headers(headers))
}

/// Solo para verificar la superficie Rust/Wasm del adaptador. No es el spike DB
/// validado: requiere binding, PostgreSQL y pruebas posteriores de RLS/TLS/pool.
pub async fn postgres_compile_probe(env: &Env, ctx: &Context) -> Result<()> {
    use tokio_postgres::types::Type;
    use worker::{postgres_tls::PassthroughTls, Error, SecureTransport, Socket};

    let database = env.hyperdrive("HYPERDRIVE")?;
    let socket = Socket::builder()
        .secure_transport(SecureTransport::StartTls)
        .connect(database.host(), database.port())?;
    let config = database
        .connection_string()
        .parse::<tokio_postgres::Config>()
        .map_err(|_| Error::RustError("Configuración PostgreSQL inválida".to_owned()))?;
    let (mut client, connection) = config
        .connect_raw(socket, PassthroughTls)
        .await
        .map_err(|_| Error::RustError("Conexión PostgreSQL fallida".to_owned()))?;
    ctx.wait_until(async move {
        let _ = connection.await;
    });
    let transaction = client
        .transaction()
        .await
        .map_err(|_| Error::RustError("No se pudo iniciar transacción".to_owned()))?;
    transaction
        .query_typed("SELECT $1::INT4", &[(&1_i32, Type::INT4)])
        .await
        .map_err(|_| Error::RustError("Consulta tipada fallida".to_owned()))?;
    transaction
        .rollback()
        .await
        .map_err(|_| Error::RustError("Rollback fallido".to_owned()))?;
    Ok(())
}
