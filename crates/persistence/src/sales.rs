//! Checkout transaccional: cuota, stock, venta confirmada e historial.
use crate::{
    reservations::{reconcile_order, reconcile_variants},
    stock::{self, Movement, StockActor},
    transaction::{begin_commerce, canonical, db, lock, read_member, set_context},
};
use liveventas_application::{
    reservations::{CreateReservation, ReservationDetail, ReservationStore},
    sales::{
        ConfirmSale, OrderDetail, OrderLine, OrderListing, OrderPage, OrderQuota, OrderSummary,
        SaleActor, SalesStore,
    },
    StoreError, StoreResult,
};
use liveventas_domain::{
    catalog::PriceMinor,
    inventory::{InventoryBalance, InventoryError},
    sales::{LineItem, SaleError},
};
use std::collections::BTreeMap;
use tokio_postgres::{
    types::{ToSql, Type},
    Client, Row, Transaction,
};
use uuid::Uuid;

mod reports;
mod settlement;

pub struct PgSales<'a> {
    client: &'a mut Client,
}

impl<'a> PgSales<'a> {
    pub fn new(client: &'a mut Client) -> Self {
        Self { client }
    }
}

fn parse_id(value: &str) -> StoreResult<Uuid> {
    Uuid::parse_str(value).map_err(|_| StoreError::Unavailable)
}

const ORDER_COLUMNS: &str = r#"
    id::text,customer_id::text,live_session_id::text,channel,commercial_status,fulfillment_status,
    currency,total_minor,created_by::text,
    coalesce((SELECT max(p.paid_after_minor) FROM liveventas_private.payment_entries p
              WHERE p.tenant_id=orders.tenant_id AND p.order_id=orders.id),0) AS net_paid_minor,
    to_char(created_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS created_at,
    to_char(expires_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS expires_at
"#;

fn order(row: &Row) -> StoreResult<OrderSummary> {
    Ok(OrderSummary {
        id: parse_id(row.get("id"))?,
        customer_id: parse_id(row.get("customer_id"))?,
        live_session_id: row
            .get::<_, Option<&str>>("live_session_id")
            .map(parse_id)
            .transpose()?,
        channel: row.get("channel"),
        commercial_status: row.get("commercial_status"),
        fulfillment_status: row.get("fulfillment_status"),
        currency: row.get("currency"),
        total_minor: row.get("total_minor"),
        net_paid_minor: row.get("net_paid_minor"),
        created_by: parse_id(row.get("created_by"))?,
        created_at: row.get("created_at"),
    })
}

struct StoredOrder {
    detail: OrderDetail,
    expires_at: Option<String>,
}

impl StoredOrder {
    fn into_reservation(self) -> StoreResult<ReservationDetail> {
        Ok(ReservationDetail {
            detail: self.detail,
            expires_at: self.expires_at.ok_or(StoreError::NotFound)?,
        })
    }
}

async fn detail(tx: &Transaction<'_>, tenant: &str, id: Uuid) -> StoreResult<StoredOrder> {
    let order_id = id.to_string();
    let params: [(&(dyn ToSql + Sync), Type); 2] = [(&tenant, Type::TEXT), (&order_id, Type::TEXT)];
    let query=format!("SELECT {ORDER_COLUMNS} FROM liveventas_private.orders WHERE tenant_id=$1::uuid AND id=$2::uuid");
    let rows = tx.query_typed(&query, &params).await.map_err(db)?;
    let row = rows.first().ok_or(StoreError::NotFound)?;
    let order = order(row)?;
    let expires_at = row.get("expires_at");
    let rows=tx.query_typed(
        "SELECT variant_id::text,qty,unit_price_minor,sku_snapshot,name_snapshot
         FROM liveventas_private.order_items WHERE tenant_id=$1::uuid AND order_id=$2::uuid ORDER BY variant_id",
        &params,
    ).await.map_err(db)?;
    let items = rows
        .iter()
        .map(|row| {
            Ok(OrderLine {
                variant_id: parse_id(row.get("variant_id"))?,
                qty: row.get("qty"),
                unit_price_minor: row.get("unit_price_minor"),
                sku_snapshot: row.get("sku_snapshot"),
                name_snapshot: row.get("name_snapshot"),
            })
        })
        .collect::<StoreResult<_>>()?;
    Ok(StoredOrder {
        detail: OrderDetail { order, items },
        expires_at,
    })
}

struct CatalogLine {
    price: PriceMinor,
    sku: String,
    name: String,
}

async fn prices(
    tx: &Transaction<'_>,
    tenant: &str,
    variants: &[String],
) -> StoreResult<BTreeMap<Uuid, CatalogLine>> {
    let rows = tx
        .query_typed(
            "SELECT v.id::text,v.active,v.sku,v.price_minor,p.name
         FROM liveventas_private.variants v JOIN liveventas_private.products p
           ON p.tenant_id=v.tenant_id AND p.id=v.product_id
         WHERE v.tenant_id=$1::uuid AND v.id=ANY($2::text[]::uuid[])",
            &[(&tenant, Type::TEXT), (&variants, Type::TEXT_ARRAY)],
        )
        .await
        .map_err(db)?;
    if rows.len() != variants.len() {
        return Err(StoreError::NotFound);
    }
    rows.iter()
        .map(|row| {
            if !row.get::<_, bool>("active") {
                return Err(StoreError::Conflict);
            }
            Ok((
                parse_id(row.get("id"))?,
                CatalogLine {
                    price: PriceMinor::new(row.get("price_minor"))
                        .map_err(|_| StoreError::Unavailable)?,
                    sku: row.get("sku"),
                    name: row.get("name"),
                },
            ))
        })
        .collect()
}

async fn sale_channel(
    tx: &Transaction<'_>,
    tenant: &str,
    live_session: Option<Uuid>,
) -> StoreResult<String> {
    let Some(id) = live_session else {
        return Ok("MANUAL".into());
    };
    let params = [
        (&tenant as &(dyn ToSql + Sync), Type::TEXT),
        (&id.to_string(), Type::TEXT),
    ];
    let rows = tx
        .query_typed(
            "SELECT channel FROM liveventas_private.live_sessions
         WHERE tenant_id=$1::uuid AND id=$2::uuid AND closed_at IS NULL FOR SHARE",
            &params,
        )
        .await
        .map_err(db)?;
    if let Some(row) = rows.first() {
        return Ok(row.get("channel"));
    }
    let visible=tx.query_typed(
        "SELECT 1 FROM liveventas_private.live_sessions WHERE tenant_id=$1::uuid AND id=$2::uuid",
        &params,
    ).await.map_err(db)?;
    if visible.is_empty() {
        Err(StoreError::NotFound)
    } else {
        Err(StoreError::Conflict)
    }
}

async fn order_month(tx: &Transaction<'_>) -> StoreResult<String> {
    let row = tx
        .query_one(
            "SELECT to_char(now() AT TIME ZONE 'America/Lima','YYYY-MM-01')",
            &[],
        )
        .await
        .map_err(db)?;
    Ok(row.get(0))
}

async fn load_quota(tx: &Transaction<'_>, tenant: &str, month: String) -> StoreResult<OrderQuota> {
    let rows = tx
        .query_typed(
            "SELECT coalesce((SELECT p.max_orders FROM liveventas_private.subscriptions s
          JOIN liveventas_private.plans p ON p.code=s.plan_code
          WHERE s.tenant_id=$1::uuid AND s.status='ACTIVE'),0) AS max_orders,
         coalesce((SELECT u.used FROM liveventas_private.order_usage u
          WHERE u.tenant_id=$1::uuid AND u.month_start=$2::date),0) AS used",
            &[(&tenant, Type::TEXT), (&month, Type::TEXT)],
        )
        .await
        .map_err(db)?;
    let row = rows.first().ok_or(StoreError::Unavailable)?;
    Ok(OrderQuota {
        month_start: month,
        used: row.get("used"),
        max_orders: row.get("max_orders"),
    })
}

async fn use_quota(tx: &Transaction<'_>, tenant: &str) -> StoreResult<()> {
    let month = order_month(tx).await?;
    lock(tx, &["order-capacity", tenant, &month]).await?;
    let quota = load_quota(tx, tenant, month).await?;
    if quota.used >= quota.max_orders {
        return Err(StoreError::Capacity);
    }
    let next = quota.used + 1;
    let statement = if quota.used > 0 {
        "UPDATE liveventas_private.order_usage SET used=$3 WHERE tenant_id=$1::uuid AND month_start=$2::date RETURNING used"
    } else {
        "INSERT INTO liveventas_private.order_usage(tenant_id,month_start,used) VALUES($1::uuid,$2::date,$3) RETURNING used"
    };
    let rows = tx
        .query_typed(
            statement,
            &[
                (&tenant, Type::TEXT),
                (&quota.month_start, Type::TEXT),
                (&next, Type::INT4),
            ],
        )
        .await
        .map_err(db)?;
    if rows.len() != 1 {
        return Err(StoreError::Forbidden);
    }
    Ok(())
}

struct SaleLine<'a> {
    line: LineItem,
    catalog: &'a CatalogLine,
    before: InventoryBalance,
    after: InventoryBalance,
}

async fn write_line(
    tx: &Transaction<'_>,
    order: Uuid,
    actor: StockActor,
    line: SaleLine<'_>,
    kind: OrderKind,
) -> StoreResult<()> {
    let tenant = actor.tenant.to_string();
    let variant = line.line.variant();
    let id = variant.to_string();
    let qty = line.line.quantity().get();
    let on_hand = line.after.on_hand();
    let reserved = line.after.reserved();
    tx.query_typed(
        "INSERT INTO liveventas_private.order_items(tenant_id,order_id,variant_id,qty,unit_price_minor,sku_snapshot,name_snapshot,stock_after,reserved_snapshot)
         VALUES($1::uuid,$2::uuid,$3::uuid,$4,$5,$6,$7,$8,$9)",
        &[
            (&tenant,Type::TEXT),(&order.to_string(),Type::TEXT),(&id,Type::TEXT),(&qty,Type::INT8),
            (&line.catalog.price.get(),Type::INT8),(&line.catalog.sku,Type::TEXT),(&line.catalog.name,Type::TEXT),
            (&on_hand,Type::INT8),(&reserved,Type::INT8),
        ],
    ).await.map_err(db)?;
    let movement = match kind {
        OrderKind::Sale => Movement::Sale(order),
        OrderKind::Reservation => Movement::Hold(order),
    };
    stock::apply(tx, actor, variant, line.before, line.after, movement).await?;
    Ok(())
}

async fn remember(
    tx: &Transaction<'_>,
    actor: SaleActor,
    id: &str,
    hash: &str,
    operation: &str,
) -> StoreResult<()> {
    let tenant = actor.tenant.to_string();
    let user = actor.user.to_string();
    tx.query_typed(
        "INSERT INTO liveventas_private.sale_requests(tenant_id,actor_id,operation,key,request_hash,order_id)
         VALUES($1::uuid,$2::uuid,$3,$4::uuid,$5,$6::uuid)",
        &[(&tenant,Type::TEXT),(&user,Type::TEXT),(&operation,Type::TEXT),(&actor.key.to_string(),Type::TEXT),(&hash,Type::TEXT),(&id,Type::TEXT)],
    ).await.map_err(db)?;
    tx.query_typed(
        "INSERT INTO liveventas_private.audit_events(id,tenant_id,actor_id,event_type,request_id)
         VALUES($1::uuid,$2::uuid,$3::uuid,$4,$1::uuid)",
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

fn hash_cart(command: &ConfirmSale) -> String {
    let mut parts = vec![
        command.customer.to_string(),
        command
            .live_session
            .map(|id| id.to_string())
            .unwrap_or_default(),
    ];
    for line in command.cart.items() {
        parts.push(line.variant().to_string());
        parts.push(line.quantity().get().to_string());
    }
    let parts: Vec<_> = parts.iter().map(String::as_str).collect();
    canonical(&parts)
}

#[derive(Clone, Copy)]
enum OrderKind {
    Sale,
    Reservation,
}
impl OrderKind {
    fn values(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Sale => ("SALE", "CONFIRMED", "CONFIRM_SALE"),
            Self::Reservation => ("RESERVATION", "HELD", "CREATE_RESERVATION"),
        }
    }
}

async fn write_order(
    tx: &Transaction<'_>,
    command: ConfirmSale,
    kind: OrderKind,
    hash: &str,
    variants: &[String],
) -> StoreResult<StoredOrder> {
    let actor = command.actor;
    let tenant = actor.tenant.to_string();
    let user = actor.user.to_string();
    let customer = command.customer.to_string();
    let customer_rows = tx
        .query_typed(
            "SELECT 1 FROM liveventas_private.customers WHERE tenant_id=$1::uuid AND id=$2::uuid",
            &[(&tenant, Type::TEXT), (&customer, Type::TEXT)],
        )
        .await
        .map_err(db)?;
    if customer_rows.is_empty() {
        return Err(StoreError::NotFound);
    }
    let channel = sale_channel(tx, &tenant, command.live_session).await?;
    use_quota(tx, &tenant).await?;
    lock(tx, &["catalog-capacity", &tenant]).await?;
    let catalog = prices(tx, &tenant, variants).await?;
    let amount = command
        .cart
        .total_minor(|id| catalog.get(&id).map(|v| v.price))
        .map_err(|_| StoreError::Invalid)?;
    let id = command.id.to_string();
    let live = command.live_session.map(|id| id.to_string());
    let (kind_name, status, operation) = kind.values();
    let inserted = tx.query_typed(
        "INSERT INTO liveventas_private.orders(id,tenant_id,customer_id,live_session_id,channel,
                                               total_minor,created_by,kind,commercial_status,expires_at)
         SELECT $1::uuid,t.id,$3::uuid,$4::uuid,$5,$6,$7::uuid,$8,$9,
                CASE WHEN $8='RESERVATION' THEN statement_timestamp()+make_interval(mins => t.reservation_ttl_minutes) END
         FROM liveventas_private.tenants t WHERE t.id=$2::uuid RETURNING id::text",
        &[(&id,Type::TEXT),(&tenant,Type::TEXT),(&customer,Type::TEXT),(&live,Type::TEXT),
          (&channel,Type::TEXT),(&amount,Type::INT8),(&user,Type::TEXT),(&kind_name,Type::TEXT),(&status,Type::TEXT)],
    ).await.map_err(db)?;
    if inserted.len() != 1 {
        return Err(StoreError::NotFound);
    }
    set_context(tx, "liveventas.sale_order", &id).await?;
    let balances = stock::lock_balances(tx, &tenant, variants).await?;
    let lines = command
        .cart
        .items()
        .iter()
        .map(|&line| {
            let before = *balances
                .get(&line.variant())
                .ok_or(StoreError::Unavailable)?;
            let after = match kind {
                OrderKind::Sale => line.deduct(before).map_err(|error| match error {
                    SaleError::InsufficientStock => StoreError::Conflict,
                    _ => StoreError::Invalid,
                }),
                OrderKind::Reservation => {
                    before
                        .reserve(line.quantity().get())
                        .map_err(|error| match error {
                            InventoryError::InsufficientStock => StoreError::Conflict,
                            _ => StoreError::Invalid,
                        })
                }
            }?;
            Ok(SaleLine {
                line,
                catalog: catalog
                    .get(&line.variant())
                    .ok_or(StoreError::Unavailable)?,
                before,
                after,
            })
        })
        .collect::<StoreResult<Vec<_>>>()?;
    for line in lines {
        write_line(tx, command.id, actor.into(), line, kind).await?;
    }
    remember(tx, actor, &id, hash, operation).await?;
    detail(tx, &tenant, command.id).await
}

impl PgSales<'_> {
    async fn create_order(
        &mut self,
        command: ConfirmSale,
        kind: OrderKind,
    ) -> StoreResult<StoredOrder> {
        let actor = command.actor;
        let tenant = actor.tenant.to_string();
        let user = actor.user.to_string();
        let key = actor.key.to_string();
        let hash = hash_cart(&command);
        let (_, status, operation) = kind.values();
        let mut tx = begin_commerce(self.client, actor.user, actor.tenant).await?;
        let rows = tx
            .query_typed(
                "SELECT order_id::text,request_hash,operation FROM liveventas_private.sale_requests
             WHERE tenant_id=$1::uuid AND actor_id=$2::uuid AND key=$3::uuid",
                &[
                    (&tenant, Type::TEXT),
                    (&user, Type::TEXT),
                    (&key, Type::TEXT),
                ],
            )
            .await
            .map_err(db)?;
        if let Some(prior) = rows.first() {
            if prior.get::<_, &str>("request_hash") != hash
                || prior.get::<_, &str>("operation") != operation
            {
                return Err(StoreError::Conflict);
            }
            let mut result = detail(&tx, &tenant, parse_id(prior.get("order_id"))?).await?;
            result.detail.order.fulfillment_status = "PENDING".into();
            result.detail.order.commercial_status = status.into();
            result.detail.order.net_paid_minor = 0;
            tx.commit().await.map_err(db)?;
            return Ok(result);
        }
        let variants: Vec<_> = command
            .cart
            .items()
            .iter()
            .map(|line| line.variant().to_string())
            .collect();
        let reconciled = reconcile_variants(&tx, actor.into(), &variants).await?;
        let result = if reconciled {
            let attempt = tx.savepoint("create_order").await.map_err(db)?;
            let result = write_order(&attempt, command, kind, &hash, &variants).await;
            match result {
                Ok(_) => attempt.commit().await.map_err(db)?,
                Err(StoreError::Unavailable) => return result,
                Err(_) => attempt.rollback().await.map_err(db)?,
            }
            result
        } else {
            Ok(write_order(&tx, command, kind, &hash, &variants).await?)
        };
        tx.commit().await.map_err(db)?;
        result
    }
}

impl ReservationStore for PgSales<'_> {
    async fn hold(&mut self, command: CreateReservation) -> StoreResult<ReservationDetail> {
        self.create_order(command, OrderKind::Reservation)
            .await?
            .into_reservation()
    }

    async fn get_reservation(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        order: Uuid,
    ) -> StoreResult<ReservationDetail> {
        let tx = begin_commerce(self.client, user, tenant).await?;
        let actor = StockActor::for_read(&tx, user, tenant).await?;
        reconcile_order(&tx, actor, order).await?;
        let result = detail(&tx, &tenant.to_string(), order)
            .await?
            .into_reservation()?;
        tx.commit().await.map_err(db)?;
        Ok(result)
    }
}

impl SalesStore for PgSales<'_> {
    async fn confirm(&mut self, command: ConfirmSale) -> StoreResult<OrderDetail> {
        Ok(self.create_order(command, OrderKind::Sale).await?.detail)
    }

    async fn get(&mut self, user: Uuid, tenant: Uuid, order: Uuid) -> StoreResult<OrderDetail> {
        let tx = read_member(self.client, user, tenant).await?;
        let result = detail(&tx, &tenant.to_string(), order).await?.detail;
        if result.order.commercial_status != "CONFIRMED" {
            return Err(StoreError::NotFound);
        }
        tx.commit().await.map_err(db)?;
        Ok(result)
    }

    async fn list(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        page: OrderPage,
    ) -> StoreResult<OrderListing> {
        if !(1..=51).contains(&page.limit) {
            return Err(StoreError::Invalid);
        }
        let tx = read_member(self.client, user, tenant).await?;
        let query=format!("SELECT {ORDER_COLUMNS} FROM liveventas_private.orders WHERE tenant_id=$1::uuid AND commercial_status='CONFIRMED' AND id>$2::uuid ORDER BY id LIMIT $3");
        let rows = tx
            .query_typed(
                &query,
                &[
                    (&tenant.to_string(), Type::TEXT),
                    (&page.after.to_string(), Type::TEXT),
                    (&page.limit, Type::INT8),
                ],
            )
            .await
            .map_err(db)?;
        let items = rows.iter().map(order).collect::<StoreResult<_>>()?;
        let quota = load_quota(&tx, &tenant.to_string(), order_month(&tx).await?).await?;
        tx.commit().await.map_err(db)?;
        Ok(OrderListing { items, quota })
    }
}
