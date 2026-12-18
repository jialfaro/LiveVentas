use super::{
    detail,
    settlement::{
        append_payment, latest_payment, payment_hash, remember, request_prior, stored_payment,
        Operation, OrderScope,
    },
    OrderKind, PgSales,
};
use crate::{
    reservations::{lock_and_reconcile, persist_transition, reconcile_order},
    stock::StockActor,
    transaction::{begin_commerce, canonical, db, set_context},
};
use liveventas_application::{
    reservations::{CreateReservation, ReservationDetail, ReservationOrder, ReservationStore},
    settlement::{PaymentReceipt, RecordPayment},
    StoreError, StoreResult,
};
use liveventas_domain::{
    inventory::AdjustmentReason,
    reservations::{PaymentIntent, ReservationError, ReservationRole, ReservationStatus},
};
use tokio_postgres::{types::Type, Transaction};
use uuid::Uuid;

async fn current_role(tx: &Transaction<'_>, actor: StockActor) -> StoreResult<ReservationRole> {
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
            reconcile_order(&tx, actor, command.order).await?;
            tx.commit().await.map_err(db)?;
            return Err(StoreError::Conflict);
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
