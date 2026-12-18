//! Transacciones completas con identidad verificada, locks y rol runtime mínimo.
use crate::transaction::{order_month, read_member};
use liveventas_application::{AddSeller, CreateTenant, StoreError, StoreResult, TenancyStore};
use liveventas_domain::{
    billing::{QuotaUsage, SubscriptionUsage},
    remaining_capacity, Member, Subscription, Tenant, Uuid,
};
use sha2::{Digest, Sha256};
use tokio_postgres::{types::Type, Client, Row, Transaction};

pub struct PgTenancy<'a> {
    client: &'a mut Client,
    #[cfg(feature = "test-support")]
    fail_after_membership: bool,
}
impl<'a> PgTenancy<'a> {
    pub fn new(client: &'a mut Client) -> Self {
        Self {
            client,
            #[cfg(feature = "test-support")]
            fail_after_membership: false,
        }
    }
    #[cfg(feature = "test-support")]
    pub fn fail_after_membership(mut self) -> Self {
        self.fail_after_membership = true;
        self
    }
}
fn db(error: tokio_postgres::Error) -> StoreError {
    match error.code().map(|c| c.code()) {
        Some("23505") => StoreError::Conflict,
        Some("23503" | "23514") => StoreError::Invalid,
        Some("42501") => StoreError::Forbidden,
        _ => StoreError::Unavailable,
    }
}
fn hash(value: &str) -> String {
    Sha256::digest(value.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn id(row: &Row, column: &str) -> StoreResult<Uuid> {
    Uuid::parse_str(row.get::<_, &str>(column)).map_err(|_| StoreError::Unavailable)
}
fn tenant(row: &Row) -> StoreResult<Tenant> {
    Ok(Tenant {
        id: id(row, "id")?,
        name: row.get("name"),
        slug: row.get("slug"),
        created_at: row.get("created_at"),
        role: row.get("role"),
    })
}
const SELECT_TENANT: &str = r#"SELECT t.id::text,t.name,t.slug,to_char(t.created_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS created_at,m.role FROM liveventas_private.tenants t JOIN liveventas_private.memberships m ON m.tenant_id=t.id AND m.status='ACTIVE' AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid"#;
async fn get_tenant(tx: &Transaction<'_>, tenant_id: Uuid) -> StoreResult<Tenant> {
    let rows = tx
        .query_typed(
            &format!("{SELECT_TENANT} WHERE t.id=$1::uuid"),
            &[(&tenant_id.to_string(), Type::TEXT)],
        )
        .await
        .map_err(db)?;
    tenant(rows.first().ok_or(StoreError::NotFound)?)
}
async fn limits(tx: &Transaction<'_>) -> StoreResult<()> {
    tx.batch_execute("SET LOCAL statement_timeout='5s'; SET LOCAL lock_timeout='3s';")
        .await
        .map_err(db)
}
async fn audit(
    tx: &Transaction<'_>,
    tenant: Uuid,
    user: Uuid,
    request: Uuid,
    event: &str,
) -> StoreResult<()> {
    // request_id es UUID generado por el adaptador; combinación única por evento.
    tx.query_typed("INSERT INTO liveventas_private.audit_events(id,tenant_id,actor_id,event_type,request_id) VALUES ($1::uuid,$2::uuid,$3::uuid,$4,$1::uuid)", &[(&request.to_string(),Type::TEXT),(&tenant.to_string(),Type::TEXT),(&user.to_string(),Type::TEXT),(&event,Type::TEXT)]).await.map_err(db)?;
    Ok(())
}

impl TenancyStore for PgTenancy<'_> {
    async fn create(&mut self, command: CreateTenant) -> StoreResult<Tenant> {
        let tx = crate::begin_identity(self.client, command.user)
            .await
            .map_err(db)?;
        limits(&tx).await?;
        let canonical = hash(command.name.as_str());
        let lock =
            Sha256::digest(format!("CREATE_TENANT:{}:{}", command.user, command.key).as_bytes());
        let lock = i64::from_be_bytes(lock[..8].try_into().map_err(|_| StoreError::Unavailable)?);
        tx.query_typed("SELECT pg_advisory_xact_lock($1)", &[(&lock, Type::INT8)])
            .await
            .map_err(db)?;
        let prior = tx.query_typed("SELECT request_hash,tenant_id::text FROM liveventas_private.onboarding_requests WHERE user_id=$1::uuid AND operation='CREATE_TENANT' AND key=$2::uuid", &[(&command.user.to_string(),Type::TEXT),(&command.key.to_string(),Type::TEXT)]).await.map_err(db)?;
        if let Some(row) = prior.first() {
            if row.get::<_, &str>("request_hash") != canonical {
                return Err(StoreError::Conflict);
            }
            let result = get_tenant(&tx, id(row, "tenant_id")?).await?;
            tx.commit().await.map_err(db)?;
            return Ok(result);
        }
        tx.query_typed("INSERT INTO liveventas_private.tenants(id,name,slug,created_by) VALUES ($1::uuid,$2,$3,$4::uuid)", &[(&command.id.to_string(),Type::TEXT),(&command.name.as_str(),Type::TEXT),(&format!("tienda-{}",command.id.simple()),Type::TEXT),(&command.user.to_string(),Type::TEXT)]).await.map_err(db)?;
        tx.query_typed("INSERT INTO liveventas_private.memberships(tenant_id,user_id,role,status) VALUES($1::uuid,$2::uuid,'OWNER','ACTIVE')", &[(&command.id.to_string(),Type::TEXT),(&command.user.to_string(),Type::TEXT)]).await.map_err(db)?;
        #[cfg(feature = "test-support")]
        if self.fail_after_membership {
            return Err(StoreError::Unavailable);
        }
        tx.query_typed("INSERT INTO liveventas_private.subscriptions(tenant_id,plan_code,status) VALUES($1::uuid,'FREE','ACTIVE')", &[(&command.id.to_string(),Type::TEXT)]).await.map_err(db)?;
        tx.query_typed("INSERT INTO liveventas_private.member_capacity(tenant_id,active_members) VALUES($1::uuid,1)", &[(&command.id.to_string(),Type::TEXT)]).await.map_err(db)?;
        audit(
            &tx,
            command.id,
            command.user,
            command.request_id,
            "TENANT_CREATED",
        )
        .await?;
        tx.query_typed("INSERT INTO liveventas_private.onboarding_requests(user_id,operation,key,request_hash,tenant_id) VALUES($1::uuid,'CREATE_TENANT',$2::uuid,$3,$4::uuid)", &[(&command.user.to_string(),Type::TEXT),(&command.key.to_string(),Type::TEXT),(&canonical,Type::TEXT),(&command.id.to_string(),Type::TEXT)]).await.map_err(db)?;
        let result = get_tenant(&tx, command.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(result)
    }
    async fn list(&mut self, user: Uuid, after: Uuid, limit: i64) -> StoreResult<Vec<Tenant>> {
        if !(1..=51).contains(&limit) {
            return Err(StoreError::Invalid);
        }
        let tx = crate::begin_identity(self.client, user).await.map_err(db)?;
        limits(&tx).await?;
        let rows = tx
            .query_typed(
                &format!("{SELECT_TENANT} WHERE t.id>$1::uuid ORDER BY t.id LIMIT $2"),
                &[(&after.to_string(), Type::TEXT), (&limit, Type::INT8)],
            )
            .await
            .map_err(db)?;
        let result = rows.iter().map(tenant).collect::<StoreResult<Vec<_>>>()?;
        tx.commit().await.map_err(db)?;
        Ok(result)
    }
    async fn get(&mut self, user: Uuid, tenant: Uuid) -> StoreResult<Tenant> {
        let tx = crate::begin_identity(self.client, user).await.map_err(db)?;
        limits(&tx).await?;
        let result = get_tenant(&tx, tenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(result)
    }
    async fn subscription(&mut self, user: Uuid, tenant: Uuid) -> StoreResult<Subscription> {
        let tx = crate::begin_identity(self.client, user).await.map_err(db)?;
        limits(&tx).await?;
        get_tenant(&tx, tenant).await?;
        let rows = tx.query_typed("SELECT s.plan_code,p.price_minor,p.max_members,c.active_members FROM liveventas_private.subscriptions s JOIN liveventas_private.plans p ON p.code=s.plan_code JOIN liveventas_private.member_capacity c ON c.tenant_id=s.tenant_id WHERE s.tenant_id=$1::uuid AND s.status='ACTIVE'", &[(&tenant.to_string(),Type::TEXT)]).await.map_err(db)?;
        let row = rows.first().ok_or(StoreError::NotFound)?;
        let result = Subscription {
            tenant_id: tenant,
            plan_code: row.get("plan_code"),
            price_minor: row.get("price_minor"),
            max_members: row.get("max_members"),
            active_members: row.get("active_members"),
        };
        tx.commit().await.map_err(db)?;
        Ok(result)
    }
    async fn subscription_usage(
        &mut self,
        user: Uuid,
        tenant: Uuid,
    ) -> StoreResult<SubscriptionUsage> {
        let tx = read_member(self.client, user, tenant).await?;
        let month = order_month(&tx).await?;
        let row = tx
            .query_typed_opt(
                "SELECT p.code,p.price_minor,p.max_variants,p.max_orders,p.max_members,
                        c.active_members,coalesce(u.used,0) AS used_orders,
                        (SELECT count(*) FROM liveventas_private.variants v
                         WHERE v.tenant_id=s.tenant_id AND v.active) AS active_variants
                 FROM liveventas_private.subscriptions s
                 JOIN liveventas_private.plans p ON p.code=s.plan_code
                 JOIN liveventas_private.member_capacity c ON c.tenant_id=s.tenant_id
                 LEFT JOIN liveventas_private.order_usage u
                   ON u.tenant_id=s.tenant_id AND u.month_start=$2::date
                 WHERE s.tenant_id=$1::uuid AND s.status='ACTIVE'",
                &[(&tenant.to_string(), Type::TEXT), (&month, Type::TEXT)],
            )
            .await
            .map_err(db)?
            .ok_or(StoreError::NotFound)?;
        let quota = |used: i64, limit: &str| {
            QuotaUsage::new(used, i64::from(row.get::<_, i32>(limit)))
                .ok_or(StoreError::Unavailable)
        };
        let result = SubscriptionUsage {
            tenant_id: tenant,
            plan_code: row.get("code"),
            price_minor: row.get("price_minor"),
            order_month_start: month,
            variants: quota(row.get("active_variants"), "max_variants")?,
            orders: quota(i64::from(row.get::<_, i32>("used_orders")), "max_orders")?,
            members: quota(
                i64::from(row.get::<_, i32>("active_members")),
                "max_members",
            )?,
        };
        tx.commit().await.map_err(db)?;
        Ok(result)
    }
    async fn add_seller(&mut self, command: AddSeller) -> StoreResult<Member> {
        let tx = crate::begin_identity(self.client, command.user)
            .await
            .map_err(db)?;
        limits(&tx).await?;
        let own = get_tenant(&tx, command.tenant).await?;
        if own.role != "OWNER" {
            return Err(StoreError::Forbidden);
        }
        let rows = tx.query_typed("SELECT active_members FROM liveventas_private.member_capacity WHERE tenant_id=$1::uuid FOR UPDATE", &[(&command.tenant.to_string(),Type::TEXT)]).await.map_err(db)?;
        let count: i32 = rows.first().ok_or(StoreError::NotFound)?.get(0);
        let canonical = hash(&command.target.to_string());
        let prior = tx.query_typed("SELECT request_hash FROM liveventas_private.membership_requests WHERE tenant_id=$1::uuid AND actor_id=$2::uuid AND key=$3::uuid", &[(&command.tenant.to_string(),Type::TEXT),(&command.user.to_string(),Type::TEXT),(&command.key.to_string(),Type::TEXT)]).await.map_err(db)?;
        if let Some(row) = prior.first() {
            if row.get::<_, &str>(0) != canonical {
                return Err(StoreError::Conflict);
            }
            tx.commit().await.map_err(db)?;
            return Ok(Member {
                tenant_id: command.tenant,
                user_id: command.target,
            });
        }
        let rows = tx.query_typed("SELECT p.max_members FROM liveventas_private.subscriptions s JOIN liveventas_private.plans p ON p.code=s.plan_code WHERE s.tenant_id=$1::uuid AND s.status='ACTIVE'", &[(&command.tenant.to_string(),Type::TEXT)]).await.map_err(db)?;
        let max: i32 = rows.first().ok_or(StoreError::NotFound)?.get(0);
        if remaining_capacity(count, max).unwrap_or(0) == 0 {
            return Err(StoreError::Capacity);
        }
        tx.query_typed("INSERT INTO liveventas_private.memberships(tenant_id,user_id,role,status) VALUES($1::uuid,$2::uuid,'SELLER','ACTIVE')", &[(&command.tenant.to_string(),Type::TEXT),(&command.target.to_string(),Type::TEXT)]).await.map_err(db)?;
        let updated=tx.query_typed("UPDATE liveventas_private.member_capacity SET active_members=active_members+1 WHERE tenant_id=$1::uuid RETURNING active_members", &[(&command.tenant.to_string(),Type::TEXT)]).await.map_err(db)?;
        if updated.len() != 1 || updated[0].get::<_, i32>(0) != count + 1 {
            return Err(StoreError::Forbidden);
        }
        audit(
            &tx,
            command.tenant,
            command.user,
            command.request_id,
            "SELLER_ADDED",
        )
        .await?;
        tx.query_typed("INSERT INTO liveventas_private.membership_requests(tenant_id,actor_id,key,request_hash,target_id) VALUES($1::uuid,$2::uuid,$3::uuid,$4,$5::uuid)", &[(&command.tenant.to_string(),Type::TEXT),(&command.user.to_string(),Type::TEXT),(&command.key.to_string(),Type::TEXT),(&canonical,Type::TEXT),(&command.target.to_string(),Type::TEXT)]).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(Member {
            tenant_id: command.tenant,
            user_id: command.target,
        })
    }
}
