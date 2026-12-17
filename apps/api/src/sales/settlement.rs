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
    sales::{
        ChangeFulfillmentRequest, FulfillmentEventResponse, FulfillmentHistory, PaymentList,
        PaymentReceiptResponse, RecordPaymentRequest,
    },
    ErrorCode,
};
use liveventas_domain::settlement::{Fulfillment, ManualPayment, PaymentMethod};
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

fn payment_dto(value: PaymentReceipt) -> PaymentReceiptResponse {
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

fn write_error(error: StoreError, message: &'static str) -> Failure {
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
            let request: RecordPaymentRequest = body(req).await?;
            let method = PaymentMethod::parse(&request.method).map_err(|_| StoreError::Invalid)?;
            let payment =
                ManualPayment::new(method, request.amount_minor, request.reference.as_deref())
                    .map_err(|_| StoreError::Invalid)?;
            let mut client = connect(env, ctx).await?;
            let entry = PgSales::new(&mut client)
                .record_payment(RecordPayment {
                    actor,
                    order,
                    id: Uuid::new_v4(),
                    payment,
                })
                .await
                .map_err(|error| {
                    write_error(
                        error,
                        "El cobro supera el saldo o la clave ya se usó con otra solicitud",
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
