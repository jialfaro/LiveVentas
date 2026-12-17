//! Spike técnico local. Identidades sintéticas fijas; no es API de autenticación.
use tokio_postgres::{config::SslMode, types::Type, Client};
use worker::{
    event, postgres_tls::PassthroughTls, Context, Env, Request, Response, Result, SecureTransport,
    Socket,
};

async fn cleared(client: &Client) -> std::result::Result<bool, &'static str> {
    let row = client
        .query_typed(
            "SELECT nullif(current_setting('liveventas.user_id',true),'')",
            &[],
        )
        .await
        .map_err(|_| "CONTEXT_QUERY_FAILED")?;
    Ok(row[0].get::<_, Option<String>>(0).is_none())
}

async fn probe(env: &Env, ctx: &Context, direct: bool) -> std::result::Result<(), &'static str> {
    let database = env
        .hyperdrive("HYPERDRIVE")
        .map_err(|_| "BINDING_MISSING")?;
    let mut config: tokio_postgres::Config = database
        .connection_string()
        .parse()
        .map_err(|_| "CONFIG_INVALID")?;
    // Directo exige STARTTLS; binding local termina TLS en el proxy oficial
    // de Wrangler, configurado verify-full hacia PostgreSQL. Sin fallback.
    let mut client = if direct {
        liveventas_persistence::connect_worker_tls(config, "127.0.0.1", 54322, ctx)
            .await
            .map_err(|_| "TLS_CONNECT_FAILED")?
    } else {
        let socket = Socket::builder()
            .secure_transport(SecureTransport::StartTls)
            .connect(database.host(), database.port())
            .map_err(|_| "SOCKET_FAILED")?;
        config.ssl_mode(SslMode::Disable);
        let (client, connection) = config
            .connect_raw(socket, PassthroughTls)
            .await
            .map_err(|_| "TLS_CONNECT_FAILED")?;
        ctx.wait_until(async move {
            let _ = connection.await;
        });
        client
    };
    let row = client
        .query_typed(
            "SELECT ssl FROM pg_stat_ssl WHERE pid=pg_backend_pid()",
            &[],
        )
        .await
        .map_err(|_| "TLS_QUERY_FAILED")?;
    if row.len() != 1 || !row[0].get::<_, bool>(0) {
        return Err("TLS_NOT_ACTIVE");
    }
    let row = client.query_typed("SELECT NOT (rolsuper OR rolbypassrls OR rolcreatedb OR rolcreaterole OR rolreplication), current_user::text FROM pg_roles WHERE rolname=current_user", &[]).await.map_err(|_| "ROLE_QUERY_FAILED")?;
    if !row[0].get::<_, bool>(0) || row[0].get::<_, String>(1) != "liveventas_probe_001" {
        return Err("ROLE_PRIVILEGED");
    }
    client
        .batch_execute("CREATE TEMP TABLE lv_001_transaction_probe (value INT NOT NULL)")
        .await
        .map_err(|_| "TEMP_FAILED")?;
    let payload = "'; SELECT 1/0; --";
    let row = client
        .query_typed("SELECT $1::text", &[(&payload, Type::TEXT)])
        .await
        .map_err(|_| "PARAM_FAILED")?;
    if row[0].get::<_, String>(0) != payload {
        return Err("PARAM_CHANGED");
    }
    for (identity, commit, fail) in [
        ("00000000-0000-4000-8000-000000000001", true, false),
        ("00000000-0000-4000-8000-000000000002", false, true),
        ("00000000-0000-4000-8000-000000000001", false, false),
    ] {
        let tx = client.transaction().await.map_err(|_| "BEGIN_FAILED")?;
        tx.query_typed(
            "SELECT set_config('liveventas.user_id',$1,true)",
            &[(&identity, Type::TEXT)],
        )
        .await
        .map_err(|_| "CONTEXT_SET_FAILED")?;
        tx.query_typed(
            "INSERT INTO lv_001_transaction_probe VALUES ($1) RETURNING value",
            &[(&1_i32, Type::INT4)],
        )
        .await
        .map_err(|_| "INSERT_FAILED")?;
        if fail && tx.query_typed("SELECT 1/0", &[]).await.is_ok() {
            return Err("EXPECTED_ERROR_MISSING");
        }
        if commit {
            tx.commit().await.map_err(|_| "COMMIT_FAILED")?;
        } else {
            tx.rollback().await.map_err(|_| "ROLLBACK_FAILED")?;
        }
        if !cleared(&client).await? {
            return Err("CONTEXT_LEAK");
        }
    }
    let rows = client
        .query_typed("SELECT count(*) FROM lv_001_transaction_probe", &[])
        .await
        .map_err(|_| "COUNT_FAILED")?;
    if rows[0].get::<_, i64>(0) != 1 {
        return Err("TRANSACTION_NOT_ATOMIC");
    }
    Ok(())
}

#[event(fetch)]
pub async fn fetch(req: Request, env: Env, ctx: Context) -> Result<Response> {
    if req.method() == worker::Method::Post && req.path() == "/probe/rls" {
        let result = async {
            let mut client = liveventas_persistence::connect_local_binding(&env, &ctx)
                .await
                .map_err(str::to_owned)?;
            liveventas_postgres_checks::run(&mut client).await
        }
        .await;
        let mut response = match result {
            Ok(()) => Response::from_json(
                &serde_json::json!({"rls":true,"bootstrap_rollback":true,"runtime_restricted":true,"context_reuse":true}),
            )?,
            Err(stage) => {
                Response::from_json(&serde_json::json!({"stage":stage}))?.with_status(502)
            }
        };
        response.headers_mut().set("Cache-Control", "no-store")?;
        return Ok(response);
    }
    if req.method() != worker::Method::Post
        || !["/probe", "/probe/direct"].contains(&req.path().as_str())
    {
        return Ok(Response::from_json(&serde_json::json!({"code":"NOT_FOUND"}))?.with_status(404));
    }
    let result = match probe(&env, &ctx, req.path() == "/probe/direct").await {
        Ok(()) => Response::from_json(
            &serde_json::json!({"tls":true,"restricted_role":true,"parameterized":true,"commit":true,"rollback":true,"context_reuse":true}),
        )?,
        Err(code) => Response::from_json(&serde_json::json!({"code":code}))?.with_status(502),
    };
    let mut result = result;
    result.headers_mut().set("Cache-Control", "no-store")?;
    Ok(result)
}
