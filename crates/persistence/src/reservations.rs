//! Reconciliación de retenciones y cambios de estado con reloj y locks PostgreSQL.
use crate::{
    stock::{self, Movement, StockActor},
    transaction::{db, set_context},
};
use liveventas_application::{StoreError, StoreResult};
use liveventas_domain::{
    reservations::{
        ReconciledReservation, Reservation, ReservationStatus, StateChange, StockEffect,
    },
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
    let result = lock_and_reconcile(tx, actor, id).await?;
    set_context(tx, "liveventas.expiring_order", "").await?;
    Ok(result.is_some_and(|reservation| reservation.expiration().is_some()))
}

/// Devuelve la decisión posterior a la conciliación. Conserva el contexto
/// de la reserva mientras el llamador registra el abono o la transición.
pub(super) async fn lock_and_reconcile(
    tx: &Transaction<'_>,
    actor: StockActor,
    id: Uuid,
) -> StoreResult<Option<ReconciledReservation>> {
    let tenant = actor.tenant.to_string();
    let order = id.to_string();
    set_context(tx, "liveventas.expiring_order", &order).await?;
    let params: [(&(dyn ToSql + Sync), Type); 2] = [(&tenant, Type::TEXT), (&order, Type::TEXT)];
    let locked = tx
        .query_typed(
            "SELECT 1 FROM liveventas_private.orders
         WHERE tenant_id=$1::uuid AND id=$2::uuid AND kind='RESERVATION' FOR UPDATE",
            &params,
        )
        .await
        .map_err(db)?;
    if locked.is_empty() {
        return Ok(None);
    }
    let rows = tx
        .query_typed(
            "SELECT o.expires_at<=clock_timestamp() AS due,o.total_minor,o.commercial_status,
                coalesce((SELECT p.paid_after_minor FROM liveventas_private.payment_entries p
                         WHERE p.tenant_id=o.tenant_id AND p.order_id=o.id
                         ORDER BY p.entry_number DESC LIMIT 1),0) AS paid
         FROM liveventas_private.orders o WHERE o.tenant_id=$1::uuid AND o.id=$2::uuid",
            &params,
        )
        .await
        .map_err(db)?;
    let row = rows.first().ok_or(StoreError::NotFound)?;
    let settlement = Settlement::new(row.get("total_minor"), row.get("paid"))
        .map_err(|_| StoreError::Unavailable)?;
    let status = ReservationStatus::parse(row.get("commercial_status"))
        .map_err(|_| StoreError::Unavailable)?;
    let state = Reservation::new(status, settlement)
        .map_err(|_| StoreError::Unavailable)?
        .reconcile(row.get("due"));
    if let Some(expiration) = state.expiration() {
        persist_transition(tx, actor, id, expiration, settlement.paid(), None)
            .await?
            .ok_or(StoreError::Unavailable)?;
        tx.query_typed(
            "INSERT INTO liveventas_private.audit_events(id,tenant_id,actor_id,event_type,request_id)
             VALUES(gen_random_uuid(),$1::uuid,$2::uuid,$3,$4::uuid)",
            &[
                (&tenant, Type::TEXT),
                (&actor.user.to_string(), Type::TEXT),
                (&format!("RESERVATION_{}", expiration.to.as_str()), Type::TEXT),
                (&actor.request_id.to_string(), Type::TEXT),
            ],
        ).await.map_err(db)?;
    }
    Ok(Some(state))
}

/// None indica que el plazo terminó entre la lectura y la escritura.
pub(super) async fn persist_transition(
    tx: &Transaction<'_>,
    actor: StockActor,
    id: Uuid,
    change: StateChange,
    paid: i64,
    reason: Option<&str>,
) -> StoreResult<Option<Uuid>> {
    let tenant = actor.tenant.to_string();
    let order = id.to_string();
    let from = change.from.as_str();
    let to = change.to.as_str();
    let check_deadline = change.from == ReservationStatus::Held
        && (change.to == ReservationStatus::Confirmed || reason.is_some());
    let written = tx
        .query_typed(
            "INSERT INTO liveventas_private.reservation_status_history
         (tenant_id,order_id,from_status,to_status,actor_id,request_id,net_paid_minor,reason)
         SELECT $1::uuid,$2::uuid,$3,$4,$5::uuid,$6::uuid,$7,$8
         WHERE NOT $9 OR EXISTS(SELECT 1 FROM liveventas_private.orders o
            WHERE o.tenant_id=$1::uuid AND o.id=$2::uuid AND o.expires_at>statement_timestamp())
         RETURNING id::text",
            &[
                (&tenant, Type::TEXT),
                (&order, Type::TEXT),
                (&from, Type::TEXT),
                (&to, Type::TEXT),
                (&actor.user.to_string(), Type::TEXT),
                (&actor.request_id.to_string(), Type::TEXT),
                (&paid, Type::INT8),
                (&reason, Type::TEXT),
                (&check_deadline, Type::BOOL),
            ],
        )
        .await
        .map_err(db)?;
    let Some(event) = written.first() else {
        return Ok(None);
    };
    let event_id = Uuid::parse_str(event.get(0)).map_err(|_| StoreError::Unavailable)?;
    if change.stock != StockEffect::Keep {
        resolve_lines(tx, actor, id, change).await?;
    }
    let updated = tx
        .query_typed(
            "UPDATE liveventas_private.orders SET commercial_status=$4
         WHERE tenant_id=$1::uuid AND id=$2::uuid AND commercial_status=$3 RETURNING id::text",
            &[
                (&tenant, Type::TEXT),
                (&order, Type::TEXT),
                (&from, Type::TEXT),
                (&to, Type::TEXT),
            ],
        )
        .await
        .map_err(db)?;
    if updated.len() != 1 {
        return Err(StoreError::Conflict);
    }
    Ok(Some(event_id))
}

async fn resolve_lines(
    tx: &Transaction<'_>,
    actor: StockActor,
    order: Uuid,
    change: StateChange,
) -> StoreResult<()> {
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
        let qty = row.get("qty");
        let (after, movement) = match change.stock {
            StockEffect::Release => (
                before.release(qty),
                Movement::Release {
                    order,
                    reason: if change.to == ReservationStatus::Expired {
                        "Reserva vencida"
                    } else {
                        "Reserva cancelada"
                    },
                },
            ),
            StockEffect::Consume => (before.consume_reserved(qty), Movement::Consume(order)),
            StockEffect::Keep => return Err(StoreError::Unavailable),
        };
        stock::apply(
            tx,
            actor,
            variant,
            before,
            after.map_err(|_| StoreError::Unavailable)?,
            movement,
        )
        .await?;
    }
    Ok(())
}
