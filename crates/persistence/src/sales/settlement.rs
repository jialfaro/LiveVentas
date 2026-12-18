use super::{parse_id, PgSales};
use crate::transaction::{canonical, db, lock, read_member, set_context};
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

pub(super) struct OrderScope {
    pub(super) tenant: String,
    pub(super) order: String,
}
impl OrderScope {
    pub(super) fn new(tenant: Uuid, order: Uuid) -> Self {
        Self {
            tenant: tenant.to_string(),
            order: order.to_string(),
        }
    }

    pub(super) fn params(&self) -> [(&(dyn ToSql + Sync), Type); 2] {
        [(&self.tenant, Type::TEXT), (&self.order, Type::TEXT)]
    }
}

#[derive(Clone, Copy)]
pub(super) enum Operation {
    RecordPayment,
    RecordRefund,
    ChangeFulfillment,
    ConfirmReservation,
    CancelReservation,
}

pub(super) enum LedgerKind {
    Receipt,
    Refund,
}

pub(super) async fn list_ledger(
    client: &mut Client,
    user: Uuid,
    tenant: Uuid,
    order: Uuid,
    page: OrderPage,
    kind: LedgerKind,
) -> StoreResult<Vec<PaymentReceipt>> {
    if !(1..=51).contains(&page.limit) {
        return Err(StoreError::Invalid);
    }
    let tx = read_member(client, user, tenant).await?;
    let scope = OrderScope::new(tenant, order);
    let allowed = match kind {
        // Los recibos se conservan visibles en cualquier estado de la reserva.
        LedgerKind::Receipt => "(kind='RESERVATION' OR commercial_status='CONFIRMED')",
        LedgerKind::Refund => "kind='RESERVATION'",
    };
    let order_query = format!(
        "SELECT 1 FROM liveventas_private.orders
         WHERE tenant_id=$1::uuid AND id=$2::uuid AND {allowed}"
    );
    if tx
        .query_typed_opt(&order_query, &scope.params())
        .await
        .map_err(db)?
        .is_none()
    {
        return Err(StoreError::NotFound);
    }
    let payment_kind = match kind {
        LedgerKind::Receipt => "RECEIPT",
        LedgerKind::Refund => "REFUND",
    };
    let [tenant, order] = scope.params();
    let query = format!(
        "SELECT {PAYMENT_COLUMNS} FROM liveventas_private.payment_entries
         WHERE tenant_id=$1::uuid AND order_id=$2::uuid AND kind=$3 AND id>$4::uuid ORDER BY id LIMIT $5"
    );
    let rows = tx
        .query_typed(
            &query,
            &[
                tenant,
                order,
                (&payment_kind, Type::TEXT),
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

impl Operation {
    fn name(self) -> &'static str {
        match self {
            Self::RecordPayment => "RECORD_PAYMENT",
            Self::RecordRefund => "RECORD_REFUND",
            Self::ChangeFulfillment => "CHANGE_FULFILLMENT",
            Self::ConfirmReservation => "CONFIRM_RESERVATION",
            Self::CancelReservation => "CANCEL_RESERVATION",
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
    let member=tx.query_typed(
        "SELECT 1 FROM liveventas_private.memberships WHERE tenant_id=$1::uuid AND user_id=$2::uuid AND status='ACTIVE'",
        &[(&scope.tenant,Type::TEXT),(&actor.user.to_string(),Type::TEXT)],
    ).await.map_err(db)?;
    if member.is_empty() {
        return Err(StoreError::NotFound);
    }
    let prior = request_prior(&tx, actor, scope, operation, hash).await?;
    Ok((tx, prior))
}

pub(super) async fn request_prior(
    tx: &Transaction<'_>,
    actor: SaleActor,
    scope: &OrderScope,
    operation: Operation,
    hash: &str,
) -> StoreResult<Option<Uuid>> {
    let user = actor.user.to_string();
    let key = actor.key.to_string();
    let name = operation.name();
    lock(tx, &["order-operation", &scope.tenant, &user, name, &key]).await?;
    let prior = tx.query_typed(
        "SELECT request_hash,coalesce(payment_id,transition_id,reservation_transition_id)::text AS result_id
         FROM liveventas_private.order_operation_requests
         WHERE tenant_id=$1::uuid AND actor_id=$2::uuid AND operation=$3 AND key=$4::uuid",
        &[(&scope.tenant,Type::TEXT),(&user,Type::TEXT),(&name,Type::TEXT),(&key,Type::TEXT)],
    ).await.map_err(db)?;
    if let Some(row) = prior.first() {
        if row.get::<_, &str>("request_hash") != hash {
            return Err(StoreError::Conflict);
        }
        return Ok(Some(parse_id(row.get("result_id"))?));
    }
    set_context(tx, "liveventas.operation_order", &scope.order).await?;
    set_context(tx, "liveventas.order_operation", name).await?;
    Ok(None)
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

pub(super) struct PaymentTail {
    id: Option<String>,
    pub(super) paid: i64,
    number: i64,
}

pub(super) async fn latest_payment(
    tx: &Transaction<'_>,
    scope: &OrderScope,
) -> StoreResult<PaymentTail> {
    // Esta lectura ocurre después del lock y ve el último asiento confirmado.
    let rows = tx
        .query_typed(
            "SELECT id::text,paid_after_minor,entry_number FROM liveventas_private.payment_entries
         WHERE tenant_id=$1::uuid AND order_id=$2::uuid ORDER BY entry_number DESC LIMIT 1",
            &scope.params(),
        )
        .await
        .map_err(db)?;
    Ok(rows.first().map_or(
        PaymentTail {
            id: None,
            paid: 0,
            number: 0,
        },
        |row| PaymentTail {
            id: Some(row.get(0)),
            paid: row.get(1),
            number: row.get(2),
        },
    ))
}

pub(super) fn payment_hash(scope: &OrderScope, command: &RecordPayment, review: bool) -> String {
    let amount = command.payment.amount().to_string();
    let mut parts = vec![
        scope.order.as_str(),
        command.payment.method().as_str(),
        &amount,
        command.payment.reference().unwrap_or_default(),
    ];
    if review {
        parts.push("REVIEW_RESOLUTION");
    }
    canonical(&parts)
}

pub(super) async fn stored_payment(
    tx: &Transaction<'_>,
    scope: &OrderScope,
    id: Uuid,
) -> StoreResult<PaymentReceipt> {
    let [tenant, order] = scope.params();
    let query = format!(
        "SELECT {PAYMENT_COLUMNS} FROM liveventas_private.payment_entries
                          WHERE tenant_id=$1::uuid AND order_id=$2::uuid AND id=$3::uuid"
    );
    let rows = tx
        .query_typed(&query, &[tenant, order, (&id.to_string(), Type::TEXT)])
        .await
        .map_err(db)?;
    receipt(rows.first().ok_or(StoreError::Unavailable)?)
}

pub(super) async fn append_payment(
    tx: &Transaction<'_>,
    scope: &OrderScope,
    command: &RecordPayment,
    tail: PaymentTail,
    after: Settlement,
    kind: &str,
    check_deadline: bool,
) -> StoreResult<Option<PaymentReceipt>> {
    let position = tail.number.checked_add(1).ok_or(StoreError::Unavailable)?;
    let [tenant, order] = scope.params();
    let query = format!(
        "INSERT INTO liveventas_private.payment_entries
         (id,tenant_id,order_id,method,amount_minor,reference,previous_id,paid_after_minor,
          balance_after_minor,created_by,kind,entry_number)
         SELECT $3::uuid,$1::uuid,$2::uuid,$4,$5,$6,$7::uuid,$8,$9,$10::uuid,$11,$12
         WHERE NOT $13 OR EXISTS(SELECT 1 FROM liveventas_private.orders o
           WHERE o.tenant_id=$1::uuid AND o.id=$2::uuid AND o.expires_at>statement_timestamp())
         RETURNING {PAYMENT_COLUMNS}"
    );
    let rows = tx
        .query_typed(
            &query,
            &[
                tenant,
                order,
                (&command.id.to_string(), Type::TEXT),
                (&command.payment.method().as_str(), Type::TEXT),
                (&command.payment.amount(), Type::INT8),
                (&command.payment.reference(), Type::TEXT),
                (&tail.id, Type::TEXT),
                (&after.paid(), Type::INT8),
                (&after.balance(), Type::INT8),
                (&command.actor.user.to_string(), Type::TEXT),
                (&kind, Type::TEXT),
                (&position, Type::INT8),
                (&check_deadline, Type::BOOL),
            ],
        )
        .await
        .map_err(db)?;
    rows.first().map(receipt).transpose()
}

pub(super) async fn remember(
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
    let (payment, transition, reservation) = match operation {
        Operation::RecordPayment | Operation::RecordRefund => (Some(id.as_str()), None, None),
        Operation::ChangeFulfillment => (None, Some(id.as_str()), None),
        Operation::ConfirmReservation | Operation::CancelReservation => {
            (None, None, Some(id.as_str()))
        }
    };
    tx.query_typed(
        "INSERT INTO liveventas_private.order_operation_requests
          (tenant_id,actor_id,operation,key,request_hash,order_id,payment_id,transition_id,reservation_transition_id)
         VALUES ($1::uuid,$2::uuid,$3,$4::uuid,$5,$6::uuid,$7::uuid,$8::uuid,$9::uuid)",
        &[
            (&scope.tenant, Type::TEXT),
            (&user, Type::TEXT),
            (&name, Type::TEXT),
            (&actor.key.to_string(), Type::TEXT),
            (&hash, Type::TEXT),
            (&scope.order, Type::TEXT),
            (&payment, Type::TEXT),
            (&transition, Type::TEXT),
            (&reservation, Type::TEXT),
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
        let hash = payment_hash(&scope, &command, false);
        let operation = Operation::RecordPayment;
        let (tx, prior) = begin(self.client, command.actor, &scope, operation, &hash).await?;
        if let Some(id) = prior {
            let result = stored_payment(&tx, &scope, id).await?;
            tx.commit().await.map_err(db)?;
            return Ok(result);
        }
        let (total, _) = locked_order(&tx, &scope).await?;
        let tail = latest_payment(&tx, &scope).await?;
        let settlement = Settlement::new(total, tail.paid).map_err(|_| StoreError::Unavailable)?;
        let after = settlement
            .apply(&command.payment)
            .map_err(|_| StoreError::Conflict)?;
        let result = append_payment(&tx, &scope, &command, tail, after, "RECEIPT", false)
            .await?
            .ok_or(StoreError::Unavailable)?;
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
        let paid = latest_payment(&tx, &scope).await?.paid;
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
        list_ledger(self.client, user, tenant, order, page, LedgerKind::Receipt).await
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
