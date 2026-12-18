use super::{parse_id, PgSales};
use crate::transaction::{canonical, db, lock, read_member};
use liveventas_application::{
    sales::{OrderPage, SaleActor},
    settlement::{
        ChangeFulfillment, FulfillmentEvent, PaymentReceipt, RecordPayment, SettlementStore,
    },
    StoreError, StoreResult,
};
use liveventas_domain::settlement::{Fulfillment, Settlement};
use tokio_postgres::{
    types::{ToSql, Type},
    Client, Row, Transaction,
};
use uuid::Uuid;

const PAYMENT_COLUMNS: &str = r#"
    id::text,order_id::text,method,amount_minor,reference,paid_after_minor,balance_after_minor,created_by::text,
    to_char(created_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS created_at
"#;
const HISTORY_COLUMNS: &str = r#"
    id::text,order_id::text,from_status,to_status,created_by::text,
    to_char(created_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS created_at
"#;

struct OrderScope {
    tenant: String,
    order: String,
}
impl OrderScope {
    fn new(tenant: Uuid, order: Uuid) -> Self {
        Self {
            tenant: tenant.to_string(),
            order: order.to_string(),
        }
    }

    fn params(&self) -> [(&(dyn ToSql + Sync), Type); 2] {
        [(&self.tenant, Type::TEXT), (&self.order, Type::TEXT)]
    }
}

#[derive(Clone, Copy)]
enum Operation {
    RecordPayment,
    ChangeFulfillment,
}
impl Operation {
    fn name(self) -> &'static str {
        match self {
            Self::RecordPayment => "RECORD_PAYMENT",
            Self::ChangeFulfillment => "CHANGE_FULFILLMENT",
        }
    }
}

fn receipt(row: &Row) -> StoreResult<PaymentReceipt> {
    Ok(PaymentReceipt {
        id: parse_id(row.get("id"))?,
        order_id: parse_id(row.get("order_id"))?,
        method: row.get("method"),
        amount_minor: row.get("amount_minor"),
        reference: row.get("reference"),
        paid_after_minor: row.get("paid_after_minor"),
        balance_after_minor: row.get("balance_after_minor"),
        created_by: parse_id(row.get("created_by"))?,
        created_at: row.get("created_at"),
    })
}

fn event(row: &Row) -> StoreResult<FulfillmentEvent> {
    Ok(FulfillmentEvent {
        id: parse_id(row.get("id"))?,
        order_id: parse_id(row.get("order_id"))?,
        from_status: row.get("from_status"),
        to_status: row.get("to_status"),
        created_by: parse_id(row.get("created_by"))?,
        created_at: row.get("created_at"),
    })
}

async fn check_order(tx: &Transaction<'_>, scope: &OrderScope) -> StoreResult<()> {
    let rows = tx
        .query_typed(
            "SELECT 1 FROM liveventas_private.orders
             WHERE tenant_id=$1::uuid AND id=$2::uuid AND commercial_status='CONFIRMED'",
            &scope.params(),
        )
        .await
        .map_err(db)?;
    if rows.is_empty() {
        return Err(StoreError::NotFound);
    }
    Ok(())
}

async fn begin<'a>(
    client: &'a mut Client,
    actor: SaleActor,
    scope: &OrderScope,
    operation: Operation,
    hash: &str,
) -> StoreResult<(Transaction<'a>, Option<Uuid>)> {
    let tx = crate::begin_identity(client, actor.user)
        .await
        .map_err(db)?;
    tx.batch_execute("SET LOCAL statement_timeout='5s'; SET LOCAL lock_timeout='3s';")
        .await
        .map_err(db)?;
    let user = actor.user.to_string();
    let key = actor.key.to_string();
    let name = operation.name();
    lock(&tx, &["order-operation", &scope.tenant, &user, name, &key]).await?;
    let member=tx.query_typed(
        "SELECT 1 FROM liveventas_private.memberships WHERE tenant_id=$1::uuid AND user_id=$2::uuid AND status='ACTIVE'",
        &[(&scope.tenant,Type::TEXT),(&user,Type::TEXT)],
    ).await.map_err(db)?;
    if member.is_empty() {
        return Err(StoreError::NotFound);
    }
    let prior = tx
        .query_typed(
            "SELECT request_hash,coalesce(payment_id,transition_id)::text AS result_id
         FROM liveventas_private.order_operation_requests
         WHERE tenant_id=$1::uuid AND actor_id=$2::uuid AND operation=$3 AND key=$4::uuid",
            &[
                (&scope.tenant, Type::TEXT),
                (&user, Type::TEXT),
                (&name, Type::TEXT),
                (&key, Type::TEXT),
            ],
        )
        .await
        .map_err(db)?;
    if let Some(row) = prior.first() {
        if row.get::<_, &str>("request_hash") != hash {
            return Err(StoreError::Conflict);
        }
        return Ok((tx, Some(parse_id(row.get("result_id"))?)));
    }
    tx.query_typed(
        "SELECT set_config('liveventas.operation_order',$1,true),set_config('liveventas.order_operation',$2,true)",
        &[(&scope.order,Type::TEXT),(&name,Type::TEXT)],
    ).await.map_err(db)?;
    Ok((tx, None))
}

async fn locked_order(tx: &Transaction<'_>, scope: &OrderScope) -> StoreResult<(i64, Fulfillment)> {
    let rows = tx
        .query_typed(
            "SELECT total_minor, fulfillment_status FROM liveventas_private.orders
         WHERE tenant_id=$1::uuid AND id=$2::uuid AND commercial_status='CONFIRMED' FOR UPDATE",
            &scope.params(),
        )
        .await
        .map_err(db)?;
    let row = rows.first().ok_or(StoreError::NotFound)?;
    let stage =
        Fulfillment::parse(row.get("fulfillment_status")).map_err(|_| StoreError::Unavailable)?;
    Ok((row.get("total_minor"), stage))
}

async fn latest_payment(
    tx: &Transaction<'_>,
    scope: &OrderScope,
) -> StoreResult<(Option<String>, i64)> {
    // Consulta separada después de tomar el lock de la orden. Así incluye el
    // cobro de otra transacción que haya terminado mientras esperábamos.
    let rows = tx
        .query_typed(
            "SELECT id::text,paid_after_minor FROM liveventas_private.payment_entries
         WHERE tenant_id=$1::uuid AND order_id=$2::uuid ORDER BY paid_after_minor DESC LIMIT 1",
            &scope.params(),
        )
        .await
        .map_err(db)?;
    Ok(rows
        .first()
        .map(|row| (Some(row.get("id")), row.get("paid_after_minor")))
        .unwrap_or((None, 0)))
}

async fn remember(
    tx: &Transaction<'_>,
    actor: SaleActor,
    scope: &OrderScope,
    operation: Operation,
    hash: &str,
    id: Uuid,
) -> StoreResult<()> {
    let user = actor.user.to_string();
    let id = id.to_string();
    let name = operation.name();
    let (payment, transition) = match operation {
        Operation::RecordPayment => (Some(id.as_str()), None),
        Operation::ChangeFulfillment => (None, Some(id.as_str())),
    };
    tx.query_typed(
        "INSERT INTO liveventas_private.order_operation_requests
          (tenant_id,actor_id,operation,key,request_hash,order_id,payment_id,transition_id)
         VALUES ($1::uuid,$2::uuid,$3,$4::uuid,$5,$6::uuid,$7::uuid,$8::uuid)",
        &[
            (&scope.tenant, Type::TEXT),
            (&user, Type::TEXT),
            (&name, Type::TEXT),
            (&actor.key.to_string(), Type::TEXT),
            (&hash, Type::TEXT),
            (&scope.order, Type::TEXT),
            (&payment, Type::TEXT),
            (&transition, Type::TEXT),
        ],
    )
    .await
    .map_err(db)?;
    tx.query_typed(
        "INSERT INTO liveventas_private.audit_events(id,tenant_id,actor_id,event_type,request_id)
         VALUES ($1::uuid,$2::uuid,$3::uuid,$4,$1::uuid)",
        &[
            (&actor.request_id.to_string(), Type::TEXT),
            (&scope.tenant, Type::TEXT),
            (&user, Type::TEXT),
            (&name, Type::TEXT),
        ],
    )
    .await
    .map_err(db)?;
    Ok(())
}

impl SettlementStore for PgSales<'_> {
    async fn record_payment(&mut self, command: RecordPayment) -> StoreResult<PaymentReceipt> {
        let scope = OrderScope::new(command.actor.tenant, command.order);
        let method = command.payment.method().as_str();
        let amount = command.payment.amount();
        let reference = command.payment.reference();
        let hash = canonical(&[
            &scope.order,
            method,
            &amount.to_string(),
            reference.unwrap_or_default(),
        ]);
        let operation = Operation::RecordPayment;
        let (tx, prior) = begin(self.client, command.actor, &scope, operation, &hash).await?;
        if let Some(id) = prior {
            let query = format!(
                "SELECT {PAYMENT_COLUMNS} FROM liveventas_private.payment_entries
                               WHERE tenant_id=$1::uuid AND order_id=$2::uuid AND id=$3::uuid"
            );
            let [tenant, order] = scope.params();
            let rows = tx
                .query_typed(&query, &[tenant, order, (&id.to_string(), Type::TEXT)])
                .await
                .map_err(db)?;
            let result = receipt(rows.first().ok_or(StoreError::Unavailable)?)?;
            tx.commit().await.map_err(db)?;
            return Ok(result);
        }
        let (total, _) = locked_order(&tx, &scope).await?;
        let (previous, paid) = latest_payment(&tx, &scope).await?;
        let settlement = Settlement::new(total, paid).map_err(|_| StoreError::Unavailable)?;
        let after = settlement
            .apply(&command.payment)
            .map_err(|_| StoreError::Conflict)?;
        let query=format!(
            "INSERT INTO liveventas_private.payment_entries
             (id,tenant_id,order_id,method,amount_minor,reference,previous_id,paid_after_minor,balance_after_minor,created_by)
             VALUES($1::uuid,$2::uuid,$3::uuid,$4,$5,$6,$7::uuid,$8,$9,$10::uuid) RETURNING {PAYMENT_COLUMNS}"
        );
        let rows = tx
            .query_typed(
                &query,
                &[
                    (&command.id.to_string(), Type::TEXT),
                    (&scope.tenant, Type::TEXT),
                    (&scope.order, Type::TEXT),
                    (&method, Type::TEXT),
                    (&amount, Type::INT8),
                    (&reference, Type::TEXT),
                    (&previous, Type::TEXT),
                    (&after.paid(), Type::INT8),
                    (&after.balance(), Type::INT8),
                    (&command.actor.user.to_string(), Type::TEXT),
                ],
            )
            .await
            .map_err(db)?;
        let result = receipt(rows.first().ok_or(StoreError::Unavailable)?)?;
        remember(&tx, command.actor, &scope, operation, &hash, command.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(result)
    }

    async fn change_fulfillment(
        &mut self,
        command: ChangeFulfillment,
    ) -> StoreResult<FulfillmentEvent> {
        let scope = OrderScope::new(command.actor.tenant, command.order);
        let to = command.to.as_str();
        let hash = canonical(&[&scope.order, to]);
        let operation = Operation::ChangeFulfillment;
        let (tx, prior) = begin(self.client, command.actor, &scope, operation, &hash).await?;
        let [tenant, order] = scope.params();
        if let Some(id) = prior {
            let query = format!(
                "SELECT {HISTORY_COLUMNS} FROM liveventas_private.order_status_history
                               WHERE tenant_id=$1::uuid AND order_id=$2::uuid AND id=$3::uuid"
            );
            let rows = tx
                .query_typed(&query, &[tenant, order, (&id.to_string(), Type::TEXT)])
                .await
                .map_err(db)?;
            let result = event(rows.first().ok_or(StoreError::Unavailable)?)?;
            tx.commit().await.map_err(db)?;
            return Ok(result);
        }
        let (total, stage) = locked_order(&tx, &scope).await?;
        let (_, paid) = latest_payment(&tx, &scope).await?;
        let settlement = Settlement::new(total, paid).map_err(|_| StoreError::Unavailable)?;
        stage
            .advance(command.to, settlement)
            .map_err(|_| StoreError::Conflict)?;
        let from = stage.as_str();
        let query=format!(
            "INSERT INTO liveventas_private.order_status_history(id,tenant_id,order_id,from_status,to_status,created_by)
             VALUES($3::uuid,$1::uuid,$2::uuid,$4,$5,$6::uuid) RETURNING {HISTORY_COLUMNS}"
        );
        let rows = tx
            .query_typed(
                &query,
                &[
                    tenant,
                    order,
                    (&command.id.to_string(), Type::TEXT),
                    (&from, Type::TEXT),
                    (&to, Type::TEXT),
                    (&command.actor.user.to_string(), Type::TEXT),
                ],
            )
            .await
            .map_err(db)?;
        let result = event(rows.first().ok_or(StoreError::Unavailable)?)?;
        let [tenant, order] = scope.params();
        let update = tx
            .query_typed(
                "UPDATE liveventas_private.orders SET fulfillment_status=$4
             WHERE tenant_id=$1::uuid AND id=$2::uuid AND fulfillment_status=$3 RETURNING id",
                &[tenant, order, (&from, Type::TEXT), (&to, Type::TEXT)],
            )
            .await
            .map_err(db)?;
        if update.len() != 1 {
            return Err(StoreError::Conflict);
        }
        remember(&tx, command.actor, &scope, operation, &hash, command.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(result)
    }

    async fn list_payments(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        order: Uuid,
        page: OrderPage,
    ) -> StoreResult<Vec<PaymentReceipt>> {
        if !(1..=51).contains(&page.limit) {
            return Err(StoreError::Invalid);
        }
        let tx = read_member(self.client, user, tenant).await?;
        let scope = OrderScope::new(tenant, order);
        check_order(&tx, &scope).await?;
        let [tenant, order] = scope.params();
        let query=format!("SELECT {PAYMENT_COLUMNS} FROM liveventas_private.payment_entries
                           WHERE tenant_id=$1::uuid AND order_id=$2::uuid AND id>$3::uuid ORDER BY id LIMIT $4");
        let rows = tx
            .query_typed(
                &query,
                &[
                    tenant,
                    order,
                    (&page.after.to_string(), Type::TEXT),
                    (&page.limit, Type::INT8),
                ],
            )
            .await
            .map_err(db)?;
        let result = rows.iter().map(receipt).collect::<StoreResult<_>>()?;
        tx.commit().await.map_err(db)?;
        Ok(result)
    }

    async fn fulfillment_history(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        order: Uuid,
    ) -> StoreResult<Vec<FulfillmentEvent>> {
        let tx = read_member(self.client, user, tenant).await?;
        let scope = OrderScope::new(tenant, order);
        check_order(&tx, &scope).await?;
        let query=format!("SELECT {HISTORY_COLUMNS} FROM liveventas_private.order_status_history
                           WHERE tenant_id=$1::uuid AND order_id=$2::uuid
                           ORDER BY CASE to_status WHEN 'PREPARING' THEN 1 WHEN 'SHIPPED' THEN 2 ELSE 3 END");
        let rows = tx.query_typed(&query, &scope.params()).await.map_err(db)?;
        let result = rows.iter().map(event).collect::<StoreResult<_>>()?;
        tx.commit().await.map_err(db)?;
        Ok(result)
    }
}
