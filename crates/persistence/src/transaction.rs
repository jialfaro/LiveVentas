//! Transacciones privadas y locks con clave canónica compartidos por los adaptadores.
use liveventas_application::{StoreError, StoreResult};
use sha2::{Digest, Sha256};
use tokio_postgres::{types::Type, Client, Transaction};
use uuid::Uuid;

pub(super) fn db(error: tokio_postgres::Error) -> StoreError {
    match error.code().map(|c| c.code()) {
        Some("23505") => StoreError::Conflict,
        Some("23503" | "23514") => StoreError::Invalid,
        Some("42501") => StoreError::Forbidden,
        _ => StoreError::Unavailable,
    }
}
fn digest(fields: &[&str]) -> [u8; 32] {
    let mut hash = Sha256::new();
    for field in fields {
        hash.update((field.len() as u64).to_be_bytes());
        hash.update(field.as_bytes());
    }
    hash.finalize().into()
}
pub(super) fn canonical(fields: &[&str]) -> String {
    digest(fields).iter().map(|b| format!("{b:02x}")).collect()
}
pub(super) async fn lock(tx: &Transaction<'_>, fields: &[&str]) -> StoreResult<()> {
    let key = i64::from_be_bytes(
        digest(fields)[..8]
            .try_into()
            .map_err(|_| StoreError::Unavailable)?,
    );
    tx.query_typed("SELECT pg_advisory_xact_lock($1)", &[(&key, Type::INT8)])
        .await
        .map_err(db)?;
    Ok(())
}

pub(super) async fn set_context(
    tx: &Transaction<'_>,
    setting: &str,
    value: &str,
) -> StoreResult<()> {
    tx.query_typed(
        "SELECT set_config($1,$2,true)",
        &[(&setting, Type::TEXT), (&value, Type::TEXT)],
    )
    .await
    .map_err(db)?;
    Ok(())
}

pub(super) async fn order_month(tx: &Transaction<'_>) -> StoreResult<String> {
    let row = tx
        .query_one(
            "SELECT to_char(now() AT TIME ZONE 'America/Lima','YYYY-MM-01')",
            &[],
        )
        .await
        .map_err(db)?;
    Ok(row.get(0))
}

pub(super) async fn begin_commerce(
    client: &mut Client,
    user: Uuid,
    tenant: Uuid,
) -> StoreResult<Transaction<'_>> {
    let tx = crate::begin_identity(client, user).await.map_err(db)?;
    tx.batch_execute("SET LOCAL statement_timeout='5s'; SET LOCAL lock_timeout='3s';")
        .await
        .map_err(db)?;
    let member = tx
        .query_typed(
            "SELECT 1 FROM liveventas_private.memberships
         WHERE tenant_id=$1::uuid AND user_id=$2::uuid AND status='ACTIVE'",
            &[
                (&tenant.to_string(), Type::TEXT),
                (&user.to_string(), Type::TEXT),
            ],
        )
        .await
        .map_err(db)?;
    if member.is_empty() {
        return Err(StoreError::NotFound);
    }
    lock(&tx, &["commerce", &tenant.to_string()]).await?;
    Ok(tx)
}

pub(super) async fn read_member(
    client: &mut Client,
    user: Uuid,
    tenant: Uuid,
) -> StoreResult<Transaction<'_>> {
    // Visibilidad, cuota y filas de una página comparten un snapshot.
    let tx = client
        .build_transaction()
        .isolation_level(tokio_postgres::IsolationLevel::RepeatableRead)
        .read_only(true)
        .start()
        .await
        .map_err(db)?;
    tx.batch_execute("SET LOCAL statement_timeout='5s'; SET LOCAL lock_timeout='3s';")
        .await
        .map_err(db)?;
    crate::set_identity(&tx, user).await.map_err(db)?;
    let member = tx
        .query_typed(
            "SELECT 1 FROM liveventas_private.memberships
         WHERE tenant_id=$1::uuid AND user_id=$2::uuid AND status='ACTIVE'",
            &[
                (&tenant.to_string(), Type::TEXT),
                (&user.to_string(), Type::TEXT),
            ],
        )
        .await
        .map_err(db)?;
    if member.is_empty() {
        return Err(StoreError::NotFound);
    }
    Ok(tx)
}
