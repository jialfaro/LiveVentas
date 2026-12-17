//! Suite contra PostgreSQL real, compartida por test nativo y Worker local.
use tokio_postgres::{types::Type, Client};
use uuid::Uuid;
const A: &str = "10000000-0000-4000-8000-000000000001";
const B: &str = "10000000-0000-4000-8000-000000000002";
const S: &str = "10000000-0000-4000-8000-000000000003";
const I: &str = "10000000-0000-4000-8000-000000000004";
const TA: &str = "20000000-0000-4000-8000-000000000001";
const TB: &str = "20000000-0000-4000-8000-000000000002";
const TC: &str = "20000000-0000-4000-8000-000000000003";
type Check<T> = Result<T, String>;
fn error(stage: &str, e: tokio_postgres::Error) -> String {
    format!(
        "{stage}: {}",
        e.code().map(|s| s.code()).unwrap_or("DRIVER")
    )
}
fn require(condition: bool, stage: &str) -> Check<()> {
    if condition {
        Ok(())
    } else {
        Err(stage.into())
    }
}

async fn clear(client: &Client) -> Check<()> {
    let rows = client
        .query_typed(
            "SELECT nullif(current_setting('liveventas.user_id',true),'')",
            &[],
        )
        .await
        .map_err(|e| error("context_read", e))?;
    require(
        rows[0].get::<_, Option<String>>(0).is_none(),
        "context_leak",
    )
}

pub async fn run(client: &mut Client) -> Check<()> {
    let rows = client.query_typed("SELECT NOT(rolsuper OR rolbypassrls OR rolcreatedb OR rolcreaterole OR rolreplication), NOT EXISTS(SELECT 1 FROM pg_auth_members WHERE member=r.oid), NOT EXISTS(SELECT 1 FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='liveventas_private' AND c.relowner=r.oid) FROM pg_roles r WHERE rolname=current_user AND rolname='liveventas_runtime'",&[]).await.map_err(|e|error("role",e))?;
    require(
        rows.len() == 1
            && rows[0].get::<_, bool>(0)
            && rows[0].get::<_, bool>(1)
            && rows[0].get::<_, bool>(2),
        "runtime_privileged",
    )?;
    let rows = client
        .query_typed(
            "SELECT ssl FROM pg_stat_ssl WHERE pid=pg_backend_pid()",
            &[],
        )
        .await
        .map_err(|e| error("tls", e))?;
    require(rows.len() == 1 && rows[0].get::<_, bool>(0), "no_tls")?;
    let rows = client.query_typed("SELECT count(*) FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='liveventas_private' AND c.relname IN ('tenants','memberships','subscriptions','audit_events','onboarding_requests') AND c.relrowsecurity AND c.relforcerowsecurity",&[]).await.map_err(|e|error("rls_flags",e))?;
    require(rows[0].get::<_, i64>(0) == 5, "rls_not_forced")?;
    let rows = client.query_typed("SELECT has_schema_privilege('anon','liveventas_private','USAGE') OR has_schema_privilege('authenticated','liveventas_private','USAGE')",&[]).await.map_err(|e|error("grants",e))?;
    require(!rows[0].get::<_, bool>(0), "data_api_schema_granted")?;
    clear(client).await?;
    let rows = client
        .query_typed("SELECT count(*) FROM liveventas_private.tenants", &[])
        .await
        .map_err(|e| error("anonymous", e))?;
    require(rows[0].get::<_, i64>(0) == 0, "no_context_reads_data")?;
    let payload = "'; SELECT 1/0; --";
    let typed = client
        .query_typed("SELECT $1::text", &[(&payload, Type::TEXT)])
        .await
        .map_err(|e| error("typed_parameter", e))?;
    let prepared = client
        .prepare("SELECT $1::text")
        .await
        .map_err(|e| error("prepare_local", e))?;
    let rows = client
        .query(&prepared, &[&payload])
        .await
        .map_err(|e| error("prepared_parameter", e))?;
    require(
        typed[0].get::<_, String>(0) == payload && rows[0].get::<_, String>(0) == payload,
        "parameter_changed",
    )?;
    drop(prepared);
    let backend = client
        .query_typed("SELECT pg_backend_pid()", &[])
        .await
        .map_err(|e| error("pid", e))?[0]
        .get::<_, i32>(0);
    for (user, own, foreign, count) in [
        (A, TA, TB, 1_i64),
        (B, TB, TA, 1),
        (S, TA, TB, 1),
        (I, TC, TB, 0),
    ] {
        let tx = client.transaction().await.map_err(|e| error("begin", e))?;
        tx.query_typed("SELECT set_config('liveventas.user_id',$1,true),set_config('liveventas.tenant_id',$2,true),set_config('liveventas.role','OWNER',true)",&[(&user,Type::TEXT),(&foreign,Type::TEXT)]).await.map_err(|e|error("context",e))?;
        let rows = tx
            .query_typed(
                "SELECT count(*) FROM liveventas_private.tenants WHERE id=($1::text)::uuid",
                &[(&own, Type::TEXT)],
            )
            .await
            .map_err(|e| error("own", e))?;
        require(rows[0].get::<_, i64>(0) == count, "own_visibility")?;
        let rows = tx
            .query_typed(
                "SELECT count(*) FROM liveventas_private.tenants WHERE id=($1::text)::uuid",
                &[(&foreign, Type::TEXT)],
            )
            .await
            .map_err(|e| error("foreign", e))?;
        require(rows[0].get::<_, i64>(0) == 0, "cross_tenant_read")?;
        let rows=tx.query_typed("UPDATE liveventas_private.tenants SET name='forbidden' WHERE id=($1::text)::uuid RETURNING id",&[(&foreign,Type::TEXT)]).await.map_err(|e|error("foreign_update",e))?;
        require(rows.is_empty(), "cross_tenant_write")?;
        let rows=tx.query_typed("UPDATE liveventas_private.tenants SET name='rollback-only' WHERE id=($1::text)::uuid RETURNING id",&[(&own,Type::TEXT)]).await.map_err(|e|error("role_update",e))?;
        require(
            rows.len() == if user == A || user == B { 1 } else { 0 },
            "seller_or_inactive_writes",
        )?;
        tx.rollback().await.map_err(|e| error("rollback", e))?;
        clear(client).await?;
    }
    for query in [
        "UPDATE liveventas_private.plans SET max_members=999",
        "UPDATE liveventas_private.memberships SET role='OWNER'",
        "DELETE FROM liveventas_private.audit_events",
        "UPDATE liveventas_private.tenants SET bootstrap_txid=txid_current()",
        "INSERT INTO liveventas_private.memberships VALUES ('20000000-0000-4000-8000-000000000002','10000000-0000-4000-8000-000000000001','OWNER','ACTIVE')",
        "INSERT INTO liveventas_private.tenants(id,name,slug,created_by) VALUES (gen_random_uuid(),'forbidden','forbidden-context','10000000-0000-4000-8000-000000000002')",
        "INSERT INTO liveventas_private.onboarding_requests(user_id,operation,key,request_hash) VALUES ('10000000-0000-4000-8000-000000000002','CREATE_TENANT',gen_random_uuid(),'forbidden-actor')",
        "SET LOCAL ROLE liveventas_migrator",
    ] {
        let tx=client.transaction().await.map_err(|e|error("begin_denial",e))?;
        tx.query_typed("SELECT set_config('liveventas.user_id',$1,true)",&[(&A,Type::TEXT)]).await.map_err(|e|error("context_denial",e))?;
        let failure=tx.query_typed(query,&[]).await.err().ok_or("forbidden_operation_succeeded")?;
        require(failure.code().map(|c|c.code())==Some("42501"),"unexpected_denial")?;
        tx.rollback().await.map_err(|e|error("denial_rollback",e))?;
        clear(client).await?;
    }
    for query in [
        "INSERT INTO liveventas_private.tenants(id,name,slug,created_by) VALUES (gen_random_uuid(),'   ','invalid-name','10000000-0000-4000-8000-000000000001')",
        "UPDATE liveventas_private.tenants SET reservation_ttl_minutes=0 WHERE id='20000000-0000-4000-8000-000000000001'",
    ] {
        let tx=client.transaction().await.map_err(|e|error("constraint_begin",e))?;
        tx.query_typed("SELECT set_config('liveventas.user_id',$1,true)",&[(&A,Type::TEXT)]).await.map_err(|e|error("constraint_context",e))?;
        let failure=tx.query_typed(query,&[]).await.err().ok_or("invalid_data_accepted")?;
        require(failure.code().map(|c|c.code())==Some("23514"),"constraint_not_enforced")?;
        tx.rollback().await.map_err(|e|error("constraint_rollback",e))?;
        clear(client).await?;
    }
    let tx = client
        .transaction()
        .await
        .map_err(|e| error("invalid_context_begin", e))?;
    tx.query_typed(
        "SELECT set_config('liveventas.user_id','invalid',true)",
        &[],
    )
    .await
    .map_err(|e| error("invalid_context_set", e))?;
    let failure = tx
        .query_typed("SELECT count(*) FROM liveventas_private.tenants", &[])
        .await
        .err()
        .ok_or("invalid_context_read_data")?;
    require(
        failure.code().map(|c| c.code()) == Some("22P02"),
        "invalid_context_not_closed",
    )?;
    tx.rollback()
        .await
        .map_err(|e| error("invalid_context_rollback", e))?;
    clear(client).await?;
    // Alta técnica completa, siempre revertida. Ningún endpoint de negocio.
    let tenant = Uuid::new_v4().to_string();
    let key = Uuid::new_v4().to_string();
    let slug = format!("rollback-probe-{tenant}");
    let tx = client
        .transaction()
        .await
        .map_err(|e| error("bootstrap_begin", e))?;
    tx.query_typed(
        "SELECT set_config('liveventas.user_id',$1,true)",
        &[(&A, Type::TEXT)],
    )
    .await
    .map_err(|e| error("bootstrap_context", e))?;
    tx.query_typed("INSERT INTO liveventas_private.tenants(id,name,slug,created_by) VALUES (($1::text)::uuid,'Rollback fixture',$2,($3::text)::uuid) RETURNING id",&[(&tenant,Type::TEXT),(&slug,Type::TEXT),(&A,Type::TEXT)]).await.map_err(|e|error("bootstrap_tenant",e))?;
    tx.query_typed("INSERT INTO liveventas_private.memberships VALUES (($1::text)::uuid,($2::text)::uuid,'OWNER','ACTIVE') RETURNING user_id",&[(&tenant,Type::TEXT),(&A,Type::TEXT)]).await.map_err(|e|error("bootstrap_member",e))?;
    tx.query_typed("INSERT INTO liveventas_private.subscriptions(tenant_id,plan_code,status) VALUES (($1::text)::uuid,'FREE','ACTIVE') RETURNING tenant_id",&[(&tenant,Type::TEXT)]).await.map_err(|e|error("bootstrap_subscription",e))?;
    tx.query_typed("INSERT INTO liveventas_private.audit_events(id,tenant_id,actor_id,event_type,request_id) VALUES (($1::text)::uuid,($2::text)::uuid,($3::text)::uuid,'tenant.created',($1::text)::uuid) RETURNING id",&[(&key,Type::TEXT),(&tenant,Type::TEXT),(&A,Type::TEXT)]).await.map_err(|e|error("bootstrap_audit",e))?;
    tx.query_typed("INSERT INTO liveventas_private.onboarding_requests(user_id,operation,key,request_hash,tenant_id) VALUES (($1::text)::uuid,'CREATE_TENANT',($2::text)::uuid,'fixture-hash',($3::text)::uuid) RETURNING key",&[(&A,Type::TEXT),(&key,Type::TEXT),(&tenant,Type::TEXT)]).await.map_err(|e|error("bootstrap_idempotency",e))?;
    tx.rollback()
        .await
        .map_err(|e| error("bootstrap_rollback", e))?;
    clear(client).await?;
    let tx = client
        .transaction()
        .await
        .map_err(|e| error("commit_begin", e))?;
    tx.query_typed(
        "SELECT set_config('liveventas.user_id',$1,true)",
        &[(&B, Type::TEXT)],
    )
    .await
    .map_err(|e| error("commit_context", e))?;
    tx.commit().await.map_err(|e| error("commit", e))?;
    clear(client).await?;
    let after = client
        .query_typed("SELECT pg_backend_pid()", &[])
        .await
        .map_err(|e| error("pid_after", e))?[0]
        .get::<_, i32>(0);
    require(backend == after, "connection_not_reused")?;
    Ok(())
}
