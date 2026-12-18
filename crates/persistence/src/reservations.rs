//! Reconciliación de retenciones con reloj y locks PostgreSQL.
use crate::{
    stock::{self, Movement, StockActor},
    transaction::{db, set_context},
};
use liveventas_application::{StoreError, StoreResult};
use liveventas_domain::{
    reservations::{Reservation, ReservationStatus, StockEffect},
    settlement::Settlement,
};
use tokio_postgres::{
    types::{ToSql, Type},
    Transaction,
};
use uuid::Uuid;

/// El llamador mantiene el lock de comercio de la tienda.
pub(super) async fn reconcile_variants(
    tx: &Transaction<'_>,
    actor: StockActor,
    variants: &[String],
) -> StoreResult<bool> {
    let orders = tx.query_typed(
        "SELECT o.id::text FROM liveventas_private.orders o
         WHERE o.tenant_id=$1::uuid AND o.kind='RESERVATION' AND o.commercial_status='HELD'
           AND o.expires_at<=statement_timestamp()
           AND EXISTS(SELECT 1 FROM liveventas_private.order_items i
              WHERE i.tenant_id=o.tenant_id AND i.order_id=o.id AND i.variant_id=ANY($2::text[]::uuid[]))
         ORDER BY o.id",
        &[(&actor.tenant.to_string(),Type::TEXT),(&variants,Type::TEXT_ARRAY)],
    ).await.map_err(db)?;
    let mut changed = false;
    for row in orders {
        let id = Uuid::parse_str(row.get(0)).map_err(|_| StoreError::Unavailable)?;
        changed |= reconcile_order(tx, actor, id).await?;
    }
    Ok(changed)
}

pub(super) async fn reconcile_order(
    tx: &Transaction<'_>,
    actor: StockActor,
    id: Uuid,
) -> StoreResult<bool> {
    set_context(tx, "liveventas.expiring_order", &id.to_string()).await?;
    let changed = expire_locked(tx, actor, id).await?;
    set_context(tx, "liveventas.expiring_order", "").await?;
    Ok(changed)
}

async fn expire_locked(tx: &Transaction<'_>, actor: StockActor, id: Uuid) -> StoreResult<bool> {
    let tenant = actor.tenant.to_string();
    let order = id.to_string();
    let params: [(&(dyn ToSql + Sync), Type); 2] = [(&tenant, Type::TEXT), (&order, Type::TEXT)];
    let locked = tx.query_typed(
        "SELECT 1 FROM liveventas_private.orders
         WHERE tenant_id=$1::uuid AND id=$2::uuid AND kind='RESERVATION' AND commercial_status='HELD'
         FOR UPDATE",
        &params,
    ).await.map_err(db)?;
    if locked.is_empty() {
        return Ok(false);
    }
    let rows = tx
        .query_typed(
            "SELECT o.expires_at<=clock_timestamp() AS due,o.total_minor,
                coalesce((SELECT max(p.paid_after_minor) FROM liveventas_private.payment_entries p
                         WHERE p.tenant_id=o.tenant_id AND p.order_id=o.id),0) AS paid
         FROM liveventas_private.orders o WHERE o.tenant_id=$1::uuid AND o.id=$2::uuid",
            &params,
        )
        .await
        .map_err(db)?;
    let row = rows.first().ok_or(StoreError::NotFound)?;
    let settlement = Settlement::new(row.get("total_minor"), row.get("paid"))
        .map_err(|_| StoreError::Unavailable)?;
    let held = Reservation::new(ReservationStatus::Held, settlement)
        .map_err(|_| StoreError::Unavailable)?;
    let Some(expiration) = held.reconcile(row.get("due")).expiration() else {
        return Ok(false);
    };
    let status = match expiration.to {
        ReservationStatus::Expired => "EXPIRED",
        ReservationStatus::ReviewRequired => "REVIEW_REQUIRED",
        _ => return Err(StoreError::Unavailable),
    };
    tx.query_typed(
        "INSERT INTO liveventas_private.reservation_status_history
         (tenant_id,order_id,from_status,to_status,actor_id,request_id)
         VALUES($1::uuid,$2::uuid,'HELD',$3,$4::uuid,$5::uuid)",
        &[
            (&tenant, Type::TEXT),
            (&order, Type::TEXT),
            (&status, Type::TEXT),
            (&actor.user.to_string(), Type::TEXT),
            (&actor.request_id.to_string(), Type::TEXT),
        ],
    )
    .await
    .map_err(db)?;
    if expiration.stock == StockEffect::Release {
        release_lines(tx, actor, id).await?;
    }
    let updated = tx
        .query_typed(
            "UPDATE liveventas_private.orders SET commercial_status=$3
         WHERE tenant_id=$1::uuid AND id=$2::uuid AND commercial_status='HELD' RETURNING id::text",
            &[
                (&tenant, Type::TEXT),
                (&order, Type::TEXT),
                (&status, Type::TEXT),
            ],
        )
        .await
        .map_err(db)?;
    if updated.len() != 1 {
        return Err(StoreError::Conflict);
    }
    tx.query_typed(
        "INSERT INTO liveventas_private.audit_events(id,tenant_id,actor_id,event_type,request_id)
         VALUES(gen_random_uuid(),$1::uuid,$2::uuid,$3,$4::uuid)",
        &[
            (&tenant, Type::TEXT),
            (&actor.user.to_string(), Type::TEXT),
            (&format!("RESERVATION_{status}"), Type::TEXT),
            (&actor.request_id.to_string(), Type::TEXT),
        ],
    )
    .await
    .map_err(db)?;
    Ok(true)
}

async fn release_lines(tx: &Transaction<'_>, actor: StockActor, order: Uuid) -> StoreResult<()> {
    let tenant = actor.tenant.to_string();
    let rows = tx
        .query_typed(
            "SELECT variant_id::text,qty FROM liveventas_private.order_items
         WHERE tenant_id=$1::uuid AND order_id=$2::uuid ORDER BY variant_id",
            &[(&tenant, Type::TEXT), (&order.to_string(), Type::TEXT)],
        )
        .await
        .map_err(db)?;
    if rows.is_empty() {
        return Err(StoreError::Unavailable);
    }
    let variants: Vec<String> = rows.iter().map(|row| row.get("variant_id")).collect();
    let balances = stock::lock_balances(tx, &tenant, &variants).await?;
    for row in rows {
        let variant =
            Uuid::parse_str(row.get("variant_id")).map_err(|_| StoreError::Unavailable)?;
        let before = *balances.get(&variant).ok_or(StoreError::Unavailable)?;
        let after = before
            .release(row.get("qty"))
            .map_err(|_| StoreError::Unavailable)?;
        stock::apply(tx, actor, variant, before, after, Movement::Release(order)).await?;
    }
    Ok(())
}
