use super::{
    failure, line_dto, order_dto, page, paginate, quota_dto,
    settlement::{manual_payment, payment_dto, write_error, Scope},
};
use crate::{
    auth::body,
    http::{json, AppResult, Failure},
    tenants::{connect, key},
};
use liveventas_application::{
    reservations::{
        ReservationDetail, ReservationListing, ReservationOrder, ReservationSettingsStore,
        ReservationStore, ReservationSummary,
    },
    sales::SaleActor,
    settlement::{PaymentReceipt, RecordPayment},
    StoreError,
};
use liveventas_contracts::{
    reservations::{
        CancelReservationRequest, ConfirmReservationRequest, RefundKind, RefundList,
        RefundReceiptResponse, ReservationKind, ReservationList, ReservationOrderResponse,
        ReservationResponse, ReservationSettingsResponse, SetReservationSettingsRequest,
    },
    sales::RecordPaymentRequest,
};
use liveventas_domain::{inventory::AdjustmentReason, reservations::ReservationTtl};
use liveventas_persistence::sales::PgSales;
use uuid::Uuid;
use worker::{Context, Env, Method, Request, Response};

pub(super) fn creation_failure(error: StoreError) -> Failure {
    if error == StoreError::Conflict {
        return write_error(
            error,
            "Revisa el stock disponible, el estado de la transmisión o la clave del pedido",
        );
    }
    failure(error)
}

fn reservation_dto(value: ReservationSummary) -> ReservationOrderResponse {
    ReservationOrderResponse {
        order: order_dto(value.order),
        kind: ReservationKind::Reservation,
        expires_at: value.expires_at,
        confirmed_at: value.confirmed_at,
    }
}

pub(super) fn detail_dto(value: ReservationDetail) -> ReservationResponse {
    ReservationResponse {
        order: reservation_dto(ReservationSummary {
            order: value.detail.order,
            expires_at: value.expires_at,
            confirmed_at: value.confirmed_at,
        }),
        items: value.detail.items.into_iter().map(line_dto).collect(),
    }
}

pub(super) fn list_dto(mut result: ReservationListing, size: usize) -> ReservationList {
    let next_cursor = paginate(&mut result.items, size, |item| item.order.id);
    ReservationList {
        items: result.items.into_iter().map(reservation_dto).collect(),
        next_cursor,
        quota: quota_dto(result.quota),
    }
}

fn refund_dto(entry: PaymentReceipt) -> RefundReceiptResponse {
    RefundReceiptResponse {
        receipt: payment_dto(entry),
        kind: RefundKind::Refund,
    }
}

pub(super) async fn handle(
    req: &mut Request,
    env: &Env,
    ctx: &Context,
    scope: Scope,
    endpoint: &str,
) -> AppResult<Response> {
    if endpoint == "refunds" && req.method() == Method::Get {
        let paging = page(req)?;
        let limit = (paging.limit - 1) as usize;
        let mut client = connect(env, ctx).await?;
        let mut items = PgSales::new(&mut client)
            .list_refunds(scope.user, scope.tenant, scope.order, paging)
            .await?;
        let next_cursor = paginate(&mut items, limit, |entry| entry.id);
        return json(
            &RefundList {
                items: items.into_iter().map(refund_dto).collect(),
                next_cursor,
            },
            200,
        );
    }
    let actor = SaleActor {
        user: scope.user,
        tenant: scope.tenant,
        request_id: scope.request_id,
        key: key(req)?,
    };
    if endpoint == "refunds" {
        let request: RecordPaymentRequest = body(req).await?;
        let payment = manual_payment(
            &request.method,
            request.amount_minor,
            request.reference.as_deref(),
        )?;
        let mut client = connect(env, ctx).await?;
        let result = PgSales::new(&mut client)
            .record_refund(RecordPayment {
                actor,
                order: scope.order,
                id: Uuid::new_v4(),
                payment,
            })
            .await
            .map_err(|error| {
                write_error(
                    error,
                    "La devolución requiere revisión y un monto dentro del neto registrado",
                )
            })?;
        return json(&refund_dto(result), 201);
    }
    let command = ReservationOrder {
        actor,
        order: scope.order,
    };
    let reason = match endpoint {
        "confirm" => {
            let _: ConfirmReservationRequest = body(req).await?;
            None
        }
        "cancel" => {
            let request: CancelReservationRequest = body(req).await?;
            Some(AdjustmentReason::new(&request.reason).map_err(|_| StoreError::Invalid)?)
        }
        _ => return Err(Failure::invalid()),
    };
    let mut client = connect(env, ctx).await?;
    let mut store = PgSales::new(&mut client);
    let result = match reason {
        Some(reason) => store.cancel_reservation(command, reason).await.map_err(|error|
            write_error(error, "Revisa el estado de la reserva, la devolución del saldo o la clave de la solicitud")
        )?,
        None => store.confirm_reservation(command).await.map_err(|error|
            write_error(error, "La confirmación requiere saldo cero, un estado válido y una clave compatible")
        )?,
    };
    json(&detail_dto(result), 200)
}

pub(super) async fn settings(
    req: &mut Request,
    env: &Env,
    ctx: &Context,
    user: Uuid,
    tenant: Uuid,
    request_id: Uuid,
) -> AppResult<Response> {
    let ttl = if req.method() == Method::Get {
        let mut client = connect(env, ctx).await?;
        PgSales::new(&mut client)
            .reservation_ttl(user, tenant)
            .await?
    } else {
        let key = key(req)?;
        let request: SetReservationSettingsRequest = body(req).await?;
        let ttl = ReservationTtl::new(request.reservation_ttl_minutes)
            .map_err(|_| StoreError::Invalid)?;
        let mut client = connect(env, ctx).await?;
        PgSales::new(&mut client)
            .set_reservation_ttl(
                SaleActor {
                    user,
                    tenant,
                    key,
                    request_id,
                },
                ttl,
            )
            .await?
    };
    json(
        &ReservationSettingsResponse {
            tenant_id: tenant,
            reservation_ttl_minutes: ttl.minutes(),
        },
        200,
    )
}
