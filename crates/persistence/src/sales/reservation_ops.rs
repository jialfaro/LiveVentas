use super::{
    detail, load_quota, order, order_month, parse_id,
    settlement::{
        append_payment, latest_payment, list_ledger, payment_hash, remember, request_prior,
        stored_payment, LedgerKind, Operation, OrderScope,
    },
    OrderKind, PgSales, ORDER_COLUMNS,
};
use crate::{
    reservations::{lock_and_reconcile, persist_transition, reconcile_order},
    stock::StockActor,
    transaction::{begin_commerce, canonical, db, read_member, set_context},
};
use liveventas_application::{
    reservations::{
        CreateReservation, ReservationDetail, ReservationListing, ReservationOrder,
        ReservationStore, ReservationSummary,
    },
    sales::OrderPage,
    settlement::{PaymentReceipt, RecordPayment, SettlementStore},
    StoreError, StoreResult,
};
use liveventas_domain::{
    inventory::AdjustmentReason,
    reservations::{PaymentIntent, ReservationError, ReservationRole, ReservationStatus},
};
use tokio_postgres::{types::Type, Transaction};
use uuid::Uuid;

pub(super) async fn current_role(
    tx: &Transaction<'_>,
    actor: StockActor,
) -> StoreResult<ReservationRole> {
    let rows = tx
        .query_typed(
            "SELECT role FROM liveventas_private.memberships
         WHERE tenant_id=$1::uuid AND user_id=$2::uuid AND status='ACTIVE'",
            &[
                (&actor.tenant.to_string(), Type::TEXT),
                (&actor.user.to_string(), Type::TEXT),
            ],
        )
        .await
        .map_err(db)?;
    match rows.first().map(|row| row.get::<_, &str>(0)) {
        Some("OWNER") => Ok(ReservationRole::Owner),
        Some("SELLER") => Ok(ReservationRole::Seller),
        Some(_) => Err(StoreError::Forbidden),
        None => Err(StoreError::NotFound),
    }
}

fn rejection(error: ReservationError) -> StoreError {
    match error {
        ReservationError::Forbidden => StoreError::Forbidden,
        _ => StoreError::Conflict,
    }
}

#[derive(Clone, Copy)]
enum CashOperation {
    Receipt(PaymentIntent),
    Refund,
}
impl CashOperation {
    fn kind(self) -> (&'static str, Operation) {
        match self {
            Self::Receipt(_) => ("RECEIPT", Operation::RecordPayment),
            Self::Refund => ("REFUND", Operation::RecordRefund),
        }
    }
}

enum Resolution {
    Confirm,
    Cancel(AdjustmentReason),
}
impl Resolution {
    fn action(&self) -> (Operation, Option<&str>) {
        match self {
            Self::Confirm => (Operation::ConfirmReservation, None),
            Self::Cancel(reason) => (Operation::CancelReservation, Some(reason.as_str())),
        }
    }
}

impl PgSales<'_> {
    pub async fn record_order_payment(
        &mut self,
        command: RecordPayment,
        intent: PaymentIntent,
    ) -> StoreResult<PaymentReceipt> {
        let scope = OrderScope::new(command.actor.tenant, command.order);
        let tx = read_member(self.client, command.actor.user, command.actor.tenant).await?;
        let target = tx
            .query_typed_opt(
                "SELECT kind FROM liveventas_private.orders WHERE tenant_id=$1::uuid AND id=$2::uuid",
                &scope.params(),
            )
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        // El tipo es inmutable. Las escrituras vuelven a comprobar membresía y estado.
        match target.as_ref().map(|row| row.get::<_, &str>(0)) {
            Some("RESERVATION") => self.record_reservation_payment(command, intent).await,
            Some("SALE") if intent == PaymentIntent::ResolveReview => Err(StoreError::Invalid),
            _ if intent == PaymentIntent::Regular => self.record_payment(command).await,
            _ => Err(StoreError::NotFound),
        }
    }

    async fn post_reservation_cash(
        &mut self,
        command: RecordPayment,
        cash: CashOperation,
    ) -> StoreResult<PaymentReceipt> {
        let actor = StockActor::from(command.actor);
        let scope = OrderScope::new(actor.tenant, command.order);
        let tx = begin_commerce(self.client, actor.user, actor.tenant).await?;
        let role = current_role(&tx, actor).await?;
        let review = matches!(cash, CashOperation::Receipt(PaymentIntent::ResolveReview));
        if (review || matches!(cash, CashOperation::Refund)) && role != ReservationRole::Owner {
            return Err(StoreError::Forbidden);
        }
        let (kind, operation) = cash.kind();
        let hash = payment_hash(&scope, &command, review);
        if let Some(id) = request_prior(&tx, command.actor, &scope, operation, &hash).await? {
            let receipt = stored_payment(&tx, &scope, id).await?;
            tx.commit().await.map_err(db)?;
            return Ok(receipt);
        }
        let state = lock_and_reconcile(&tx, actor, command.order)
            .await?
            .ok_or(StoreError::NotFound)?;
        let regular = matches!(cash, CashOperation::Receipt(PaymentIntent::Regular));
        if regular && state.reservation().status() == ReservationStatus::Expired {
            tx.commit().await.map_err(db)?;
            return Err(StoreError::ReservationPaymentExpired);
        }
        let after = match cash {
            CashOperation::Receipt(intent) => state.record(&command.payment, role, intent),
            CashOperation::Refund => state.refund(&command.payment, role),
        };
        let after = match after {
            Ok(state) => state,
            Err(error) => {
                tx.commit().await.map_err(db)?;
                return Err(rejection(error));
            }
        };
        let tail = latest_payment(&tx, &scope).await?;
        set_context(
            &tx,
            "liveventas.review_resolution",
            if review { "1" } else { "0" },
        )
        .await?;
        let receipt = append_payment(
            &tx,
            &scope,
            &command,
            tail,
            after.settlement(),
            kind,
            after.status() == ReservationStatus::Held,
        )
        .await?;
        let Some(receipt) = receipt else {
            let state = lock_and_reconcile(&tx, actor, command.order)
                .await?
                .ok_or(StoreError::NotFound)?;
            tx.commit().await.map_err(db)?;
            return Err(
                if regular && state.reservation().status() == ReservationStatus::Expired {
                    StoreError::ReservationPaymentExpired
                } else {
                    StoreError::Conflict
                },
            );
        };
        remember(&tx, command.actor, &scope, operation, &hash, command.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(receipt)
    }

    async fn resolve_reservation(
        &mut self,
        command: ReservationOrder,
        resolution: Resolution,
    ) -> StoreResult<ReservationDetail> {
        let actor = StockActor::from(command.actor);
        let scope = OrderScope::new(actor.tenant, command.order);
        let tx = begin_commerce(self.client, actor.user, actor.tenant).await?;
        let role = current_role(&tx, actor).await?;
        let (operation, reason) = resolution.action();
        let hash = canonical(&[&scope.order, reason.unwrap_or_default()]);
        if let Some(id) = request_prior(&tx, command.actor, &scope, operation, &hash).await? {
            let result = transition_snapshot(&tx, &scope, command.order, id, role).await?;
            tx.commit().await.map_err(db)?;
            return Ok(result);
        }
        let state = lock_and_reconcile(&tx, actor, command.order)
            .await?
            .ok_or(StoreError::NotFound)?;
        let change = match resolution {
            Resolution::Confirm => state.confirm(role),
            Resolution::Cancel(_) => state.cancel(role),
        };
        let change = match change {
            Ok(change) => change,
            Err(error) => {
                tx.commit().await.map_err(db)?;
                return Err(rejection(error));
            }
        };
        let Some(event) = persist_transition(
            &tx,
            actor,
            command.order,
            change,
            state.reservation().settlement().paid(),
            reason,
        )
        .await?
        else {
            reconcile_order(&tx, actor, command.order).await?;
            tx.commit().await.map_err(db)?;
            return Err(StoreError::Conflict);
        };
        remember(&tx, command.actor, &scope, operation, &hash, event).await?;
        let result = detail(&tx, &scope.tenant, command.order)
            .await?
            .into_reservation()?;
        tx.commit().await.map_err(db)?;
        Ok(result)
    }
}

async fn transition_snapshot(
    tx: &Transaction<'_>,
    scope: &OrderScope,
    order_id: Uuid,
    event: Uuid,
    role: ReservationRole,
) -> StoreResult<ReservationDetail> {
    let [tenant, order] = scope.params();
    let rows=tx.query_typed(
        "SELECT from_status,to_status,net_paid_minor FROM liveventas_private.reservation_status_history
         WHERE tenant_id=$1::uuid AND order_id=$2::uuid AND id=$3::uuid",
        &[tenant,order,(&event.to_string(),Type::TEXT)],
    ).await.map_err(db)?;
    let row = rows.first().ok_or(StoreError::Unavailable)?;
    let status: &str = row.get("to_status");
    if (row.get::<_, &str>("from_status") == "REVIEW_REQUIRED" || status == "REVIEW_REQUIRED")
        && role != ReservationRole::Owner
    {
        return Err(StoreError::Forbidden);
    }
    let mut result = detail(tx, &scope.tenant, order_id)
        .await?
        .into_reservation()?;
    result.detail.order.commercial_status = status.into();
    result.detail.order.net_paid_minor = row
        .get::<_, Option<i64>>("net_paid_minor")
        .ok_or(StoreError::Unavailable)?;
    result.detail.order.fulfillment_status = "PENDING".into();
    if status != "CONFIRMED" {
        result.confirmed_at = None;
    }
    Ok(result)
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

    async fn list_reservations(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        request_id: Uuid,
        page: OrderPage,
        status: Option<ReservationStatus>,
    ) -> StoreResult<ReservationListing> {
        if !(1..=51).contains(&page.limit) {
            return Err(StoreError::Invalid);
        }
        let tx = begin_commerce(self.client, user, tenant).await?;
        let tenant_id = tenant.to_string();
        let actor = StockActor {
            user,
            tenant,
            request_id,
        };
        // Selecciona la página por el estado efectivo a un solo instante. Solo
        // reconcilia las filas observadas, en el mismo orden que el cursor.
        let candidates = tx
            .query_typed(
                "WITH candidates AS (
                SELECT o.id,o.commercial_status,o.id::text AS order_id,
                    o.commercial_status='HELD' AND o.expires_at<=statement_timestamp() AS due
                FROM liveventas_private.orders o
                WHERE o.tenant_id=$1::uuid AND o.kind='RESERVATION' AND o.id>$2::uuid
             )
             SELECT order_id,due FROM candidates c
             WHERE $3::text IS NULL OR $3=CASE WHEN c.due THEN
                CASE WHEN coalesce((SELECT p.paid_after_minor
                    FROM liveventas_private.payment_entries p
                    WHERE p.tenant_id=$1::uuid AND p.order_id=c.id
                    ORDER BY p.entry_number DESC LIMIT 1),0)=0
                THEN 'EXPIRED' ELSE 'REVIEW_REQUIRED' END
             ELSE c.commercial_status END
             ORDER BY id LIMIT $4",
                &[
                    (&tenant_id, Type::TEXT),
                    (&page.after.to_string(), Type::TEXT),
                    (&status.map(ReservationStatus::as_str), Type::TEXT),
                    (&page.limit, Type::INT8),
                ],
            )
            .await
            .map_err(db)?;
        let mut ids = Vec::with_capacity(candidates.len());
        for candidate in &candidates {
            let id: &str = candidate.get("order_id");
            if candidate.get("due") {
                reconcile_order(&tx, actor, parse_id(id)?).await?;
            }
            ids.push(id.to_owned());
        }
        let query = format!(
            "SELECT {ORDER_COLUMNS} FROM liveventas_private.orders
             WHERE tenant_id=$1::uuid AND id=ANY($2::text[]::uuid[]) ORDER BY id"
        );
        let rows = tx
            .query_typed(
                &query,
                &[(&tenant_id, Type::TEXT), (&ids, Type::TEXT_ARRAY)],
            )
            .await
            .map_err(db)?;
        let items = rows
            .iter()
            .map(|row| {
                Ok(ReservationSummary {
                    order: order(row)?,
                    expires_at: row
                        .get::<_, Option<String>>("expires_at")
                        .ok_or(StoreError::Unavailable)?,
                    confirmed_at: row.get("confirmed_at"),
                })
            })
            .collect::<StoreResult<_>>()?;
        let quota = load_quota(&tx, &tenant_id, order_month(&tx).await?).await?;
        tx.commit().await.map_err(db)?;
        Ok(ReservationListing { items, quota })
    }

    async fn record_reservation_payment(
        &mut self,
        command: RecordPayment,
        intent: PaymentIntent,
    ) -> StoreResult<PaymentReceipt> {
        self.post_reservation_cash(command, CashOperation::Receipt(intent))
            .await
    }

    async fn record_refund(&mut self, command: RecordPayment) -> StoreResult<PaymentReceipt> {
        self.post_reservation_cash(command, CashOperation::Refund)
            .await
    }

    async fn list_refunds(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        order: Uuid,
        page: OrderPage,
    ) -> StoreResult<Vec<PaymentReceipt>> {
        list_ledger(self.client, user, tenant, order, page, LedgerKind::Refund).await
    }

    async fn confirm_reservation(
        &mut self,
        command: ReservationOrder,
    ) -> StoreResult<ReservationDetail> {
        self.resolve_reservation(command, Resolution::Confirm).await
    }

    async fn cancel_reservation(
        &mut self,
        command: ReservationOrder,
        reason: AdjustmentReason,
    ) -> StoreResult<ReservationDetail> {
        self.resolve_reservation(command, Resolution::Cancel(reason))
            .await
    }
}
