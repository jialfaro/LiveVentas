use super::{reservation_ops::current_role, PgSales};
use crate::{
    stock::StockActor,
    transaction::{begin_commerce, db, read_member},
};
use liveventas_application::{
    reservations::ReservationSettingsStore, sales::SaleActor, StoreError, StoreResult,
};
use liveventas_domain::reservations::{ReservationRole, ReservationTtl};
use tokio_postgres::{types::Type, Transaction};
use uuid::Uuid;

async fn load(tx: &Transaction<'_>, tenant: &str) -> StoreResult<ReservationTtl> {
    let row = tx
        .query_typed_opt(
            "SELECT reservation_ttl_minutes FROM liveventas_private.tenants WHERE id=$1::uuid",
            &[(&tenant, Type::TEXT)],
        )
        .await
        .map_err(db)?
        .ok_or(StoreError::NotFound)?;
    ReservationTtl::new(row.get(0)).map_err(|_| StoreError::Unavailable)
}

impl ReservationSettingsStore for PgSales<'_> {
    async fn reservation_ttl(&mut self, user: Uuid, tenant: Uuid) -> StoreResult<ReservationTtl> {
        let tx = read_member(self.client, user, tenant).await?;
        let ttl = load(&tx, &tenant.to_string()).await?;
        tx.commit().await.map_err(db)?;
        Ok(ttl)
    }

    async fn set_reservation_ttl(
        &mut self,
        actor: SaleActor,
        ttl: ReservationTtl,
    ) -> StoreResult<ReservationTtl> {
        let tx = begin_commerce(self.client, actor.user, actor.tenant).await?;
        if current_role(&tx, StockActor::from(actor)).await? != ReservationRole::Owner {
            return Err(StoreError::Forbidden);
        }
        let tenant = actor.tenant.to_string();
        let user = actor.user.to_string();
        let key = actor.key.to_string();
        let request_id = actor.request_id.to_string();
        let minutes = ttl.minutes();
        let previous = tx
            .query_typed_opt(
                "SELECT ttl_minutes FROM liveventas_private.reservation_settings_requests
                 WHERE tenant_id=$1::uuid AND actor_id=$2::uuid AND key=$3::uuid",
                &[
                    (&tenant, Type::TEXT),
                    (&user, Type::TEXT),
                    (&key, Type::TEXT),
                ],
            )
            .await
            .map_err(db)?;
        if let Some(row) = previous {
            if row.get::<_, i32>(0) != minutes {
                return Err(StoreError::Conflict);
            }
            tx.commit().await.map_err(db)?;
            return Ok(ttl);
        }
        let old = load(&tx, &tenant).await?.minutes();
        let updated = tx
            .query_typed_opt(
                "UPDATE liveventas_private.tenants SET reservation_ttl_minutes=$2
                 WHERE id=$1::uuid RETURNING reservation_ttl_minutes",
                &[(&tenant, Type::TEXT), (&minutes, Type::INT4)],
            )
            .await
            .map_err(db)?;
        if updated.is_none() {
            return Err(StoreError::Forbidden);
        }
        tx.query_typed(
            "INSERT INTO liveventas_private.reservation_settings_requests
                (tenant_id,actor_id,key,previous_ttl_minutes,ttl_minutes,request_id)
             VALUES($1::uuid,$2::uuid,$3::uuid,$4,$5,$6::uuid)",
            &[
                (&tenant, Type::TEXT),
                (&user, Type::TEXT),
                (&key, Type::TEXT),
                (&old, Type::INT4),
                (&minutes, Type::INT4),
                (&request_id, Type::TEXT),
            ],
        )
        .await
        .map_err(db)?;
        tx.query_typed(
            "INSERT INTO liveventas_private.audit_events(id,tenant_id,actor_id,event_type,request_id)
             VALUES(gen_random_uuid(),$1::uuid,$2::uuid,'RESERVATION_TTL_CHANGED',$3::uuid)",
            &[(&tenant, Type::TEXT), (&user, Type::TEXT), (&request_id, Type::TEXT)],
        ).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ttl)
    }
}
