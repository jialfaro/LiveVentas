use super::{page, paginate};
use crate::{
    auth::body,
    http::{json, AppResult, Failure},
    tenants::{connect, key},
};
use liveventas_application::{
    sales::SaleActor,
    settlement::{
        ChangeFulfillment, FulfillmentEvent, PaymentReceipt, RecordPayment, SettlementStore,
    },
    StoreError,
};
use liveventas_contracts::{
    reservations::ReservationPaymentRequest,
    sales::{
        ChangeFulfillmentRequest, FulfillmentEventResponse, FulfillmentHistory, PaymentList,
        PaymentReceiptResponse,
    },
    ErrorCode,
};
use liveventas_domain::{
    reservations::PaymentIntent,
    settlement::{Fulfillment, ManualPayment, PaymentMethod},
};
use liveventas_persistence::sales::PgSales;
use uuid::Uuid;
use worker::{Context, Env, Method, Request, Response};

pub(super) enum Target {
    Payments,
    Fulfillment,
}

pub(super) struct Scope {
    pub user: Uuid,
    pub tenant: Uuid,
    pub order: Uuid,
    pub request_id: Uuid,
}

pub(super) fn payment_dto(value: PaymentReceipt) -> PaymentReceiptResponse {
    PaymentReceiptResponse {
        id: value.id,
        order_id: value.order_id,
        recording: "MANUAL".into(),
        method: value.method,
        amount_minor: value.amount_minor,
        reference: value.reference,
        paid_after_minor: value.paid_after_minor,
        balance_after_minor: value.balance_after_minor,
        created_by: value.created_by,
        created_at: value.created_at,
    }
}

fn event_dto(value: FulfillmentEvent) -> FulfillmentEventResponse {
    FulfillmentEventResponse {
        id: value.id,
        order_id: value.order_id,
        from_status: value.from_status,
        to_status: value.to_status,
        created_by: value.created_by,
        created_at: value.created_at,
    }
}

pub(super) fn write_error(error: StoreError, message: &'static str) -> Failure {
    if error == StoreError::Conflict {
        Failure {
            status: 409,
            code: ErrorCode::Conflict,
            message,
        }
    } else {
        error.into()
    }
}

pub(super) fn manual_payment(
    method: &str,
    amount: i64,
    reference: Option<&str>,
) -> AppResult<ManualPayment> {
    let method = PaymentMethod::parse(method).map_err(|_| StoreError::Invalid)?;
    ManualPayment::new(method, amount, reference).map_err(|_| StoreError::Invalid.into())
}

pub(super) async fn handle(
    req: &mut Request,
    env: &Env,
    ctx: &Context,
    scope: Scope,
    target: Target,
) -> AppResult<Response> {
    let Scope {
        user,
        tenant,
        order,
        request_id,
    } = scope;
    match (target, req.method()) {
        (Target::Payments, Method::Get) => {
            let paging = page(req)?;
            let limit = (paging.limit - 1) as usize;
            let mut client = connect(env, ctx).await?;
            let mut items = PgSales::new(&mut client)
                .list_payments(user, tenant, order, paging)
                .await?;
            let next_cursor = paginate(&mut items, limit, |row| row.id);
            json(
                &PaymentList {
                    items: items.into_iter().map(payment_dto).collect(),
                    next_cursor,
                },
                200,
            )
        }
        (Target::Payments, Method::Post) => {
            let actor = SaleActor {
                user,
                tenant,
                request_id,
                key: key(req)?,
            };
            let request: ReservationPaymentRequest = body(req).await?;
            let payment = manual_payment(
                &request.method,
                request.amount_minor,
                request.reference.as_deref(),
            )?;
            let intent = if request.review_resolution {
                PaymentIntent::ResolveReview
            } else {
                PaymentIntent::Regular
            };
            let mut client = connect(env, ctx).await?;
            let entry = PgSales::new(&mut client)
                .record_order_payment(RecordPayment {
                    actor,
                    order,
                    id: Uuid::new_v4(),
                    payment,
                }, intent)
                .await
                .map_err(|error| {
                    write_error(
                        error,
                        "Revisa el saldo, el estado del pedido o la clave de la solicitud. En revisión se requiere resolución explícita del OWNER",
                    )
                })?;
            json(&payment_dto(entry), 201)
        }
        (Target::Fulfillment, Method::Get) => {
            let mut client = connect(env, ctx).await?;
            let items = PgSales::new(&mut client)
                .fulfillment_history(user, tenant, order)
                .await?;
            json(
                &FulfillmentHistory {
                    items: items.into_iter().map(event_dto).collect(),
                },
                200,
            )
        }
        (Target::Fulfillment, Method::Post) => {
            let actor = SaleActor {
                user,
                tenant,
                request_id,
                key: key(req)?,
            };
            let request: ChangeFulfillmentRequest = body(req).await?;
            let to = Fulfillment::parse(&request.status).map_err(|_| StoreError::Invalid)?;
            if to == Fulfillment::Pending {
                return Err(StoreError::Invalid.into());
            }
            let mut client = connect(env, ctx).await?;
            let history=PgSales::new(&mut client).change_fulfillment(ChangeFulfillment {actor,order,id:Uuid::new_v4(),to})
                .await.map_err(|error|write_error(error,"La etapa requiere saldo cero y una transición válida, o la clave ya se usó"))?;
            json(&event_dto(history), 200)
        }
        _ => Err(Failure::invalid()),
    }
}
