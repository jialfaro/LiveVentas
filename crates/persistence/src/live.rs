//! Transmisiones por tienda con cambios y reintentos atómicos.
use crate::transaction::{canonical, db, lock, read_member};
use liveventas_application::{
    live::{CloseLive, LiveActor, LivePage, LiveSession, LiveStore, StartLive},
    StoreError, StoreResult,
};
use tokio_postgres::{types::Type, Client, Row, Transaction};
use uuid::Uuid;

pub struct PgLive<'a> {
    client: &'a mut Client,
}

impl<'a> PgLive<'a> {
    pub fn new(client: &'a mut Client) -> Self {
        Self { client }
    }
}

const SESSION_COLUMNS: &str = r#"
    id::text,channel,label,started_by::text,closed_by::text,
    to_char(started_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS started_at,
    to_char(closed_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS closed_at
"#;

fn parse_uuid(value: &str) -> StoreResult<Uuid> {
    Uuid::parse_str(value).map_err(|_| StoreError::Unavailable)
}

fn session(row: &Row) -> StoreResult<LiveSession> {
    Ok(LiveSession {
        id: parse_uuid(row.get("id"))?,
        channel: row.get("channel"),
        label: row.get("label"),
        started_by: parse_uuid(row.get("started_by"))?,
        started_at: row.get("started_at"),
        closed_by: row
            .get::<_, Option<&str>>("closed_by")
            .map(parse_uuid)
            .transpose()?,
        closed_at: row.get("closed_at"),
    })
}

async fn get(tx: &Transaction<'_>, tenant: Uuid, id: Uuid) -> StoreResult<LiveSession> {
    let query = format!("SELECT {SESSION_COLUMNS} FROM liveventas_private.live_sessions WHERE tenant_id=$1::uuid AND id=$2::uuid");
    let rows = tx
        .query_typed(
            &query,
            &[
                (&tenant.to_string(), Type::TEXT),
                (&id.to_string(), Type::TEXT),
            ],
        )
        .await
        .map_err(db)?;
    session(rows.first().ok_or(StoreError::NotFound)?)
}

async fn begin<'a>(
    client: &'a mut Client,
    actor: LiveActor,
    operation: &str,
    hash: &str,
) -> StoreResult<(Transaction<'a>, Option<LiveSession>)> {
    let tx = crate::begin_identity(client, actor.user)
        .await
        .map_err(db)?;
    tx.batch_execute("SET LOCAL statement_timeout='5s'; SET LOCAL lock_timeout='3s';")
        .await
        .map_err(db)?;
    lock(
        &tx,
        &[
            "live-request",
            &actor.tenant.to_string(),
            &actor.user.to_string(),
            operation,
            &actor.key.to_string(),
        ],
    )
    .await?;
    let member = tx
        .query_typed(
            "SELECT 1 FROM liveventas_private.memberships
         WHERE tenant_id=$1::uuid AND user_id=$2::uuid AND status='ACTIVE'",
            &[
                (&actor.tenant.to_string(), Type::TEXT),
                (&actor.user.to_string(), Type::TEXT),
            ],
        )
        .await
        .map_err(db)?;
    if member.is_empty() {
        return Err(StoreError::NotFound);
    }
    let prior = tx
        .query_typed(
            "SELECT request_hash,session_id::text FROM liveventas_private.live_requests
         WHERE tenant_id=$1::uuid AND actor_id=$2::uuid AND operation=$3 AND key=$4::uuid",
            &[
                (&actor.tenant.to_string(), Type::TEXT),
                (&actor.user.to_string(), Type::TEXT),
                (&operation, Type::TEXT),
                (&actor.key.to_string(), Type::TEXT),
            ],
        )
        .await
        .map_err(db)?;
    let Some(prior) = prior.first() else {
        return Ok((tx, None));
    };
    if prior.get::<_, &str>("request_hash") != hash {
        return Err(StoreError::Conflict);
    }
    let mut result = get(&tx, actor.tenant, parse_uuid(prior.get("session_id"))?).await?;
    if operation == "START_LIVE" {
        // La respuesta de alta sigue siendo la original después de un cierre.
        result.closed_by = None;
        result.closed_at = None;
    }
    Ok((tx, Some(result)))
}

async fn remember(
    tx: &Transaction<'_>,
    actor: LiveActor,
    operation: &str,
    hash: &str,
    id: Uuid,
) -> StoreResult<()> {
    let tenant = actor.tenant.to_string();
    let user = actor.user.to_string();
    tx.query_typed(
        "INSERT INTO liveventas_private.live_requests(tenant_id,actor_id,operation,key,request_hash,session_id)
         VALUES ($1::uuid,$2::uuid,$3,$4::uuid,$5,$6::uuid)",
         &[
             (&tenant, Type::TEXT), (&user, Type::TEXT), (&operation, Type::TEXT),
             (&actor.key.to_string(), Type::TEXT), (&hash, Type::TEXT), (&id.to_string(), Type::TEXT),
         ],
    ).await.map_err(db)?;
    tx.query_typed(
        "INSERT INTO liveventas_private.audit_events(id,tenant_id,actor_id,event_type,request_id)
         VALUES ($1::uuid,$2::uuid,$3::uuid,$4,$1::uuid)",
        &[
            (&actor.request_id.to_string(), Type::TEXT),
            (&tenant, Type::TEXT),
            (&user, Type::TEXT),
            (&operation, Type::TEXT),
        ],
    )
    .await
    .map_err(db)?;
    Ok(())
}

impl LiveStore for PgLive<'_> {
    async fn start(&mut self, command: StartLive) -> StoreResult<LiveSession> {
        let actor = command.actor;
        let channel = command.channel.as_str();
        let label = command.label.as_str();
        let operation = "START_LIVE";
        let hash = canonical(&[channel, label]);
        let (tx, prior) = begin(self.client, actor, operation, &hash).await?;
        if let Some(result) = prior {
            tx.commit().await.map_err(db)?;
            return Ok(result);
        }
        let query = format!(
            "INSERT INTO liveventas_private.live_sessions(id,tenant_id,channel,label,started_by)
             VALUES($1::uuid,$2::uuid,$3,$4,$5::uuid) RETURNING {SESSION_COLUMNS}"
        );
        let rows = tx
            .query_typed(
                &query,
                &[
                    (&command.id.to_string(), Type::TEXT),
                    (&actor.tenant.to_string(), Type::TEXT),
                    (&channel, Type::TEXT),
                    (&label, Type::TEXT),
                    (&actor.user.to_string(), Type::TEXT),
                ],
            )
            .await
            .map_err(db)?;
        let result = session(rows.first().ok_or(StoreError::Unavailable)?)?;
        remember(&tx, actor, operation, &hash, result.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(result)
    }

    async fn close(&mut self, command: CloseLive) -> StoreResult<LiveSession> {
        let actor = command.actor;
        let operation = "CLOSE_LIVE";
        let hash = canonical(&[&command.id.to_string()]);
        let (tx, prior) = begin(self.client, actor, operation, &hash).await?;
        if let Some(result) = prior {
            tx.commit().await.map_err(db)?;
            return Ok(result);
        }
        // UPDATE toma el lock de fila. Bajo READ COMMITTED el siguiente cierre
        // reevalúa el predicado si la fila cambió durante la espera.
        let query = format!(
            "UPDATE liveventas_private.live_sessions
             SET closed_by=$3::uuid,closed_at=greatest(clock_timestamp(),started_at)
             WHERE tenant_id=$1::uuid AND id=$2::uuid AND closed_at IS NULL RETURNING {SESSION_COLUMNS}"
        );
        let rows = tx
            .query_typed(
                &query,
                &[
                    (&actor.tenant.to_string(), Type::TEXT),
                    (&command.id.to_string(), Type::TEXT),
                    (&actor.user.to_string(), Type::TEXT),
                ],
            )
            .await
            .map_err(db)?;
        let Some(row) = rows.first() else {
            get(&tx, actor.tenant, command.id).await?;
            return Err(StoreError::Conflict);
        };
        let result = session(row)?;
        remember(&tx, actor, operation, &hash, result.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(result)
    }

    async fn list(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        page: LivePage,
    ) -> StoreResult<Vec<LiveSession>> {
        if !(1..=51).contains(&page.limit) {
            return Err(StoreError::Invalid);
        }
        let tx = read_member(self.client, user, tenant).await?;
        let query = format!(
            "SELECT {SESSION_COLUMNS} FROM liveventas_private.live_sessions
             WHERE tenant_id=$1::uuid AND id>$2::uuid
               AND ($3::boolean IS NULL OR (closed_at IS NULL)=$3)
             ORDER BY id LIMIT $4"
        );
        let rows = tx
            .query_typed(
                &query,
                &[
                    (&tenant.to_string(), Type::TEXT),
                    (&page.after.to_string(), Type::TEXT),
                    (&page.open, Type::BOOL),
                    (&page.limit, Type::INT8),
                ],
            )
            .await
            .map_err(db)?;
        let results = rows.iter().map(session).collect::<StoreResult<_>>()?;
        tx.commit().await.map_err(db)?;
        Ok(results)
    }
}
