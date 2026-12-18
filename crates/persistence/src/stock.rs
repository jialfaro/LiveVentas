//! Aplicación de movimientos de stock con su evidencia inmutable en la transacción.
use crate::transaction::{db, set_context};
use liveventas_application::{catalog::CatalogActor, sales::SaleActor, StoreError, StoreResult};
use liveventas_domain::inventory::InventoryBalance;
use std::collections::BTreeMap;
use tokio_postgres::{types::Type, Row, Transaction};
use uuid::Uuid;

#[derive(Clone, Copy)]
pub(super) struct StockActor {
    pub tenant: Uuid,
    pub user: Uuid,
    pub request_id: Uuid,
}

impl StockActor {
    pub(super) async fn for_read(
        tx: &Transaction<'_>,
        user: Uuid,
        tenant: Uuid,
    ) -> StoreResult<Self> {
        let row = tx
            .query_one("SELECT gen_random_uuid()::text", &[])
            .await
            .map_err(db)?;
        let request_id = Uuid::parse_str(row.get(0)).map_err(|_| StoreError::Unavailable)?;
        Ok(Self {
            tenant,
            user,
            request_id,
        })
    }
}

impl From<SaleActor> for StockActor {
    fn from(actor: SaleActor) -> Self {
        Self {
            tenant: actor.tenant,
            user: actor.user,
            request_id: actor.request_id,
        }
    }
}

impl From<CatalogActor> for StockActor {
    fn from(actor: CatalogActor) -> Self {
        Self {
            tenant: actor.tenant,
            user: actor.user,
            request_id: actor.request_id,
        }
    }
}

pub(super) enum Movement<'a> {
    Adjustment { id: Uuid, reason: &'a str },
    Sale(Uuid),
    Hold(Uuid),
    Release { order: Uuid, reason: &'static str },
    Consume(Uuid),
}

pub(super) fn balance(row: &Row) -> StoreResult<InventoryBalance> {
    InventoryBalance::new(row.get("on_hand"), row.get("reserved"))
        .map_err(|_| StoreError::Unavailable)
}

pub(super) async fn lock_balances(
    tx: &Transaction<'_>,
    tenant: &str,
    variants: &[String],
) -> StoreResult<BTreeMap<Uuid, InventoryBalance>> {
    let rows = tx
        .query_typed(
            "SELECT variant_id::text,on_hand,reserved FROM liveventas_private.inventory
             WHERE tenant_id=$1::uuid AND variant_id=ANY($2::text[]::uuid[])
             ORDER BY variant_id FOR UPDATE",
            &[(&tenant, Type::TEXT), (&variants, Type::TEXT_ARRAY)],
        )
        .await
        .map_err(db)?;
    if rows.len() != variants.len() {
        return Err(StoreError::Unavailable);
    }
    rows.iter()
        .map(|row| {
            let id = Uuid::parse_str(row.get("variant_id")).map_err(|_| StoreError::Unavailable)?;
            Ok((id, balance(row)?))
        })
        .collect()
}

pub(super) async fn apply(
    tx: &Transaction<'_>,
    actor: StockActor,
    variant: Uuid,
    before: InventoryBalance,
    after: InventoryBalance,
    movement: Movement<'_>,
) -> StoreResult<Row> {
    let (id, order, kind, reason) = match movement {
        Movement::Adjustment { id, reason } => (Some(id), None, "DIRECT", reason),
        Movement::Sale(order) => (None, Some(order), "DIRECT", "Venta confirmada"),
        Movement::Hold(order) => (None, Some(order), "HOLD", "Reserva creada"),
        Movement::Release { order, reason } => (None, Some(order), "RELEASE", reason),
        Movement::Consume(order) => (None, Some(order), "CONSUME", "Reserva confirmada"),
    };
    let id = id.map(|id| id.to_string());
    let tenant = actor.tenant.to_string();
    let variant = variant.to_string();
    let order = order.map(|id| id.to_string());
    let rows = tx.query_typed(
        r#"INSERT INTO liveventas_private.stock_movements
           (id,tenant_id,variant_id,order_id,movement_kind,delta_on_hand,delta_reserved,
            resulting_on_hand,resulting_reserved,reason,actor_id,request_id)
           VALUES(coalesce($1::uuid,gen_random_uuid()),$2::uuid,$3::uuid,$4::uuid,$5,$6,$7,$8,$9,$10,$11::uuid,$12::uuid)
           RETURNING id::text AS movement_id,variant_id::text,delta_on_hand,reason,actor_id::text,
                     resulting_on_hand AS on_hand,resulting_reserved AS reserved,
                     to_char(created_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS result_created_at"#,
        &[
            (&id,Type::TEXT),(&tenant,Type::TEXT),(&variant,Type::TEXT),(&order,Type::TEXT),(&kind,Type::TEXT),
            (&(after.on_hand()-before.on_hand()),Type::INT8),(&(after.reserved()-before.reserved()),Type::INT8),
            (&after.on_hand(),Type::INT8),(&after.reserved(),Type::INT8),(&reason,Type::TEXT),
            (&actor.user.to_string(),Type::TEXT),(&actor.request_id.to_string(),Type::TEXT),
        ],
    ).await.map_err(db)?;
    let row = rows.into_iter().next().ok_or(StoreError::Unavailable)?;
    set_context(tx, "liveventas.stock_movement", row.get("movement_id")).await?;
    let updated = tx
        .query_typed(
            "UPDATE liveventas_private.inventory SET on_hand=$3,reserved=$4
         WHERE tenant_id=$1::uuid AND variant_id=$2::uuid AND on_hand=$5 AND reserved=$6
         RETURNING on_hand,reserved",
            &[
                (&tenant, Type::TEXT),
                (&variant, Type::TEXT),
                (&after.on_hand(), Type::INT8),
                (&after.reserved(), Type::INT8),
                (&before.on_hand(), Type::INT8),
                (&before.reserved(), Type::INT8),
            ],
        )
        .await
        .map_err(db)?;
    let result = updated.first().ok_or(StoreError::Conflict)?;
    if balance(result)? != after {
        return Err(StoreError::Unavailable);
    }
    set_context(tx, "liveventas.stock_movement", "").await?;
    Ok(row)
}
