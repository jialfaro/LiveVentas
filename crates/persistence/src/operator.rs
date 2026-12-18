use crate::{
    billing::{usage, usage_query},
    transaction::{db, lock},
};
use liveventas_application::{
    operator::{ActivatePeriod, OperatorStore, OperatorTenant, Period},
    StoreError, StoreResult,
};
use tokio_postgres::{types::Type, Client, Row, Transaction};
use uuid::Uuid;

pub struct PgOperator<'a> {
    client: &'a mut Client,
    revision: Uuid,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct OperatorAccess {
    pub factor: Uuid,
    pub revision: Uuid,
}

impl<'a> PgOperator<'a> {
    pub fn new(client: &'a mut Client, revision: Uuid) -> Self {
        Self { client, revision }
    }

    pub async fn access(client: &mut Client, user: Uuid) -> StoreResult<OperatorAccess> {
        let tx = lock_access(client, user).await?;
        let access = active_access(&tx).await;
        tx.commit().await.map_err(db)?;
        access
    }

    async fn begin(&mut self, user: Uuid) -> StoreResult<Transaction<'_>> {
        let tx = lock_access(self.client, user).await?;
        match active_access(&tx).await {
            Ok(grant) if grant.revision == self.revision => Ok(tx),
            result => {
                tx.rollback().await.map_err(db)?;
                Err(result.err().unwrap_or(StoreError::Forbidden))
            }
        }
    }
}

async fn lock_access(client: &mut Client, user: Uuid) -> StoreResult<Transaction<'_>> {
    let tx = crate::begin_identity(client, user).await.map_err(db)?;
    tx.batch_execute("SET LOCAL statement_timeout='5s'; SET LOCAL lock_timeout='3s';")
        .await
        .map_err(db)?;
    // El procedimiento local de acceso toma el mismo bloqueo exclusivo.
    tx.query_typed(
        "SELECT pg_advisory_xact_lock_shared(hashtextextended('operator-access:' || $1,0))",
        &[(&user.to_string(), Type::TEXT)],
    )
    .await
    .map_err(db)?;
    Ok(tx)
}

async fn active_access(tx: &Transaction<'_>) -> StoreResult<OperatorAccess> {
    let row = tx
        .query_opt(
            "SELECT factor_id::text,access_revision::text FROM liveventas_private.operator_memberships
             WHERE user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
               AND status='ACTIVE' AND role='OPERATOR' AND factor_id IS NOT NULL",
            &[],
        )
        .await
        .map_err(db)?
        .ok_or(StoreError::Forbidden)?;
    Ok(OperatorAccess {
        factor: Uuid::parse_str(row.get(0)).map_err(|_| StoreError::Unavailable)?,
        revision: Uuid::parse_str(row.get(1)).map_err(|_| StoreError::Unavailable)?,
    })
}

async fn require_tenant(tx: &Transaction<'_>, tenant: &str) -> StoreResult<()> {
    tx.query_typed_opt(
        "SELECT id FROM liveventas_private.tenants WHERE id=$1::uuid",
        &[(&tenant, Type::TEXT)],
    )
    .await
    .map_err(db)?
    .ok_or(StoreError::NotFound)?;
    Ok(())
}

const SELECT_PERIOD: &str = r#"SELECT p.plan_code,
    to_char(p.starts_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS starts_at,
    to_char(p.ends_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS ends_at,
    a.operator_id::text,a.request_id::text
    FROM liveventas_private.subscription_periods p
    LEFT JOIN liveventas_private.operator_subscription_activations a USING(tenant_id,starts_at)"#;

fn period(row: &Row) -> StoreResult<Period> {
    let uuid = |column: &str| {
        row.get::<_, Option<&str>>(column)
            .map(Uuid::parse_str)
            .transpose()
            .map_err(|_| StoreError::Unavailable)
    };
    Ok(Period {
        plan_code: row.get("plan_code"),
        starts_at: row.get("starts_at"),
        ends_at: row.get("ends_at"),
        operator_id: uuid("operator_id")?,
        request_id: uuid("request_id")?,
    })
}

async fn activation(
    tx: &Transaction<'_>,
    tenant: &str,
    operator: &str,
    key: &str,
) -> StoreResult<Option<Period>> {
    let sql = format!(
        "{SELECT_PERIOD} WHERE a.tenant_id=$1::uuid AND a.operator_id=$2::uuid AND a.key=$3::uuid"
    );
    tx.query_typed_opt(
        &sql,
        &[
            (&tenant, Type::TEXT),
            (&operator, Type::TEXT),
            (&key, Type::TEXT),
        ],
    )
    .await
    .map_err(db)?
    .as_ref()
    .map(period)
    .transpose()
}

impl OperatorStore for PgOperator<'_> {
    async fn list_tenants(
        &mut self,
        user: Uuid,
        after: Uuid,
        limit: i64,
    ) -> StoreResult<Vec<OperatorTenant>> {
        let tx = self.begin(user).await?;
        if !(1..=51).contains(&limit) {
            return Err(StoreError::Invalid);
        }
        let sql = format!(
            "{} WHERE t.id>$1::uuid ORDER BY t.id LIMIT $2",
            usage_query()
        );
        let rows = tx
            .query_typed(
                &sql,
                &[(&after.to_string(), Type::TEXT), (&limit, Type::INT8)],
            )
            .await
            .map_err(db)?;
        let result = rows
            .iter()
            .map(|row| {
                Ok(OperatorTenant {
                    name: row.get("name"),
                    usage: usage(row)?,
                })
            })
            .collect::<StoreResult<_>>()?;
        tx.commit().await.map_err(db)?;
        Ok(result)
    }

    async fn history(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        before: Option<&str>,
        limit: i64,
    ) -> StoreResult<Vec<Period>> {
        let tx = self.begin(user).await?;
        let tenant = tenant.to_string();
        require_tenant(&tx, &tenant).await?;
        if !(1..=51).contains(&limit) {
            return Err(StoreError::Invalid);
        }
        let sql = format!(
            "{SELECT_PERIOD} WHERE p.tenant_id=$1::uuid AND p.starts_at<coalesce($2::timestamptz,'infinity')
             ORDER BY p.starts_at DESC LIMIT $3"
        );
        let rows = tx
            .query_typed(
                &sql,
                &[
                    (&tenant, Type::TEXT),
                    (&before, Type::TEXT),
                    (&limit, Type::INT8),
                ],
            )
            .await
            .map_err(|error| match error.code().map(|code| code.code()) {
                Some("22007" | "22008") => StoreError::Invalid,
                _ => db(error),
            })?;
        let result = rows.iter().map(period).collect::<StoreResult<_>>()?;
        tx.commit().await.map_err(db)?;
        Ok(result)
    }

    async fn activate(&mut self, command: ActivatePeriod) -> StoreResult<Period> {
        let tx = self.begin(command.user).await?;
        let tenant = command.tenant.to_string();
        let operator = command.user.to_string();
        let key = command.key.to_string();
        let plan = command.plan.code();
        require_tenant(&tx, &tenant).await?;
        lock(&tx, &["commerce", &tenant]).await?;
        if let Some(prior) = activation(&tx, &tenant, &operator, &key).await? {
            if prior.plan_code != plan {
                return Err(StoreError::Conflict);
            }
            tx.commit().await.map_err(db)?;
            return Ok(prior);
        }
        tx.query_typed(
            "WITH period AS (
                 INSERT INTO liveventas_private.subscription_periods(tenant_id,plan_code,starts_at,ends_at)
                 VALUES ($1::uuid,$2,statement_timestamp(),
                         ((statement_timestamp() AT TIME ZONE 'America/Lima') + interval '1 month') AT TIME ZONE 'America/Lima')
                 RETURNING tenant_id,starts_at
             )
             INSERT INTO liveventas_private.operator_subscription_activations(tenant_id,starts_at,operator_id,key,request_id)
             SELECT tenant_id,starts_at,$3::uuid,$4::uuid,$5::uuid FROM period",
            &[(&tenant, Type::TEXT), (&plan, Type::TEXT), (&operator, Type::TEXT),
              (&key, Type::TEXT), (&command.request_id.to_string(), Type::TEXT)],
        ).await.map_err(db)?;
        let result = activation(&tx, &tenant, &operator, &key)
            .await?
            .ok_or(StoreError::Unavailable)?;
        tx.commit().await.map_err(db)?;
        Ok(result)
    }
}
