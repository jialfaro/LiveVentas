use crate::{
    auth::body,
    http::{json, AppResult, Failure},
    tenants::{authorize, connect, key},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use liveventas_application::{
    reservations::ReservationStore,
    sales::{
        ConfirmSale, OrderDetail, OrderLine, OrderPage, OrderQuota, OrderSummary, SaleActor,
        SalesStore,
    },
    StoreError,
};
use liveventas_contracts::{
    reservations::{CreateOrderRequest, OrderIntentKind},
    sales::{OrderList, OrderQuotaResponse, OrderResponse, SaleLineResponse, SaleResponse},
    ErrorCode,
};
use liveventas_domain::{
    reservations::ReservationStatus,
    sales::{Cart, LineItem, SaleQuantity, MAX_LINES},
};
use liveventas_persistence::sales::PgSales;
use std::borrow::Cow;
use uuid::Uuid;
use worker::{Context, Env, Method, Request, Response};

mod reports;
mod reservations;
mod settlement;

fn failure(error: StoreError) -> Failure {
    match error {
        StoreError::Conflict => Failure {
            status: 409, code: ErrorCode::Conflict,
            message: "La venta entra en conflicto con el stock, el estado de la transmisión o la clave del pedido",
        },
        StoreError::Capacity => Failure {
            status: 409, code: ErrorCode::CapacityExceeded,
            message: "Tu plan alcanzó el límite de pedidos del mes o no está activo",
        },
        _ => error.into(),
    }
}

fn order_dto(order: OrderSummary) -> OrderResponse {
    OrderResponse {
        id: order.id,
        customer_id: order.customer_id,
        live_session_id: order.live_session_id,
        channel: order.channel,
        commercial_status: order.commercial_status,
        fulfillment_status: order.fulfillment_status,
        currency: order.currency,
        total_minor: order.total_minor,
        net_paid_minor: order.net_paid_minor,
        balance_minor: order.total_minor - order.net_paid_minor,
        created_by: order.created_by,
        created_at: order.created_at,
    }
}

fn sale_dto(sale: OrderDetail) -> SaleResponse {
    SaleResponse {
        order: order_dto(sale.order),
        items: sale.items.into_iter().map(line_dto).collect(),
    }
}

fn line_dto(line: OrderLine) -> SaleLineResponse {
    SaleLineResponse {
        variant_id: line.variant_id,
        qty: line.qty,
        unit_price_minor: line.unit_price_minor,
        sku_snapshot: line.sku_snapshot,
        name_snapshot: line.name_snapshot,
    }
}

fn quota_dto(quota: OrderQuota) -> OrderQuotaResponse {
    OrderQuotaResponse {
        month_start: quota.month_start,
        used: quota.used,
        max_orders: quota.max_orders,
    }
}

fn page(req: &Request) -> AppResult<OrderPage> {
    parse_page(req.url()?.query_pairs())
}

fn parse_page<'a>(
    pairs: impl IntoIterator<Item = (Cow<'a, str>, Cow<'a, str>)>,
) -> AppResult<OrderPage> {
    let mut after = None;
    let mut limit = None;
    for (key, value) in pairs {
        match key.as_ref() {
            "cursor" if after.is_none() && value.len() == 22 => {
                let bytes = URL_SAFE_NO_PAD
                    .decode(value.as_bytes())
                    .map_err(|_| Failure::invalid())?;
                after = Some(Uuid::from_slice(&bytes).map_err(|_| Failure::invalid())?);
            }
            "limit" if limit.is_none() => {
                let size = value.parse::<i64>().map_err(|_| Failure::invalid())?;
                if !(1..=50).contains(&size) {
                    return Err(Failure::invalid());
                }
                limit = Some(size);
            }
            _ => return Err(Failure::invalid()),
        }
    }
    Ok(OrderPage {
        after: after.unwrap_or(Uuid::nil()),
        limit: limit.unwrap_or(20) + 1,
    })
}

fn order_page(req: &Request) -> AppResult<(OrderPage, bool, Option<ReservationStatus>)> {
    let url = req.url()?;
    let mut reservation = false;
    let mut status = None;
    let mut paging = Vec::new();
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "kind" if !reservation && value == "RESERVATION" => reservation = true,
            "status" if status.is_none() => {
                status = Some(ReservationStatus::parse(&value).map_err(|_| Failure::invalid())?);
            }
            _ => paging.push((key, value)),
        }
    }
    if status.is_some() && !reservation {
        return Err(Failure::invalid());
    }
    Ok((parse_page(paging)?, reservation, status))
}

fn paginate<T>(items: &mut Vec<T>, limit: usize, id: impl FnOnce(&T) -> Uuid) -> Option<String> {
    let more = items.len() > limit;
    items.truncate(limit);
    if more {
        items
            .last()
            .map(|item| URL_SAFE_NO_PAD.encode(id(item).as_bytes()))
    } else {
        None
    }
}

fn cart(request: &CreateOrderRequest) -> AppResult<Cart> {
    if request.customer_id.is_nil()
        || request.live_session_id.is_some_and(|id| id.is_nil())
        || request.items.is_empty()
        || request.items.len() > MAX_LINES
    {
        return Err(failure(StoreError::Invalid));
    }
    let lines = request
        .items
        .iter()
        .map(|line| {
            let qty = SaleQuantity::new(line.qty)?;
            LineItem::new(line.variant_id, qty)
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| failure(StoreError::Invalid))?;
    Cart::new(lines).map_err(|_| failure(StoreError::Invalid))
}

pub async fn handle(
    req: &mut Request,
    env: &Env,
    ctx: &Context,
    request_id: Uuid,
) -> AppResult<Response> {
    let user = authorize(req, env).await?;
    let path = req.path();
    let segments: Vec<_> = path.split('/').collect();
    let tenant = Uuid::parse_str(segments[3]).map_err(|_| Failure::invalid())?;
    match &segments[4..] {
        ["dashboard"] => reports::dashboard(req, env, ctx, user, tenant).await,
        ["orders", "export"] => reports::export(req, env, ctx, user, tenant).await,
        ["reservation-settings"] => {
            reservations::settings(req, env, ctx, user, tenant, request_id).await
        }
        ["orders"] if req.method() == Method::Post => {
            let actor = SaleActor {
                user,
                tenant,
                key: key(req)?,
                request_id,
            };
            let request: CreateOrderRequest = body(req).await?;
            let cart = cart(&request)?;
            let mut client = connect(env, ctx).await?;
            let command = ConfirmSale {
                actor,
                id: Uuid::new_v4(),
                customer: request.customer_id,
                live_session: request.live_session_id,
                cart,
            };
            let mut store = PgSales::new(&mut client);
            match request.kind {
                OrderIntentKind::Sale => json(
                    &sale_dto(store.confirm(command).await.map_err(failure)?),
                    201,
                ),
                OrderIntentKind::Reservation => {
                    let hold = store
                        .hold(command)
                        .await
                        .map_err(reservations::creation_failure)?;
                    json(&reservations::detail_dto(hold), 201)
                }
            }
        }
        ["orders"] => {
            let (page, reservation, status) = order_page(req)?;
            let size = (page.limit - 1) as usize;
            let mut client = connect(env, ctx).await?;
            let mut store = PgSales::new(&mut client);
            if reservation {
                let result = store
                    .list_reservations(user, tenant, request_id, page, status)
                    .await?;
                return json(&reservations::list_dto(result, size), 200);
            }
            let mut result = store.list(user, tenant, page).await?;
            let next_cursor = paginate(&mut result.items, size, |order| order.id);
            json(
                &OrderList {
                    items: result.items.into_iter().map(order_dto).collect(),
                    next_cursor,
                    quota: quota_dto(result.quota),
                },
                200,
            )
        }
        ["orders", id] => {
            let id = Uuid::parse_str(id).map_err(|_| Failure::invalid())?;
            let url = req.url()?;
            let mut query = url.query_pairs();
            let reservation = match query.next() {
                None => false,
                Some((key, value))
                    if key == "kind" && value == "RESERVATION" && query.next().is_none() =>
                {
                    true
                }
                _ => return Err(Failure::invalid()),
            };
            let mut client = connect(env, ctx).await?;
            let mut store = PgSales::new(&mut client);
            if reservation {
                let hold = store.get_reservation(user, tenant, id).await?;
                return json(&reservations::detail_dto(hold), 200);
            }
            let order = store.get(user, tenant, id).await?;
            json(&sale_dto(order), 200)
        }
        ["orders", id, endpoint @ ("refunds" | "confirm" | "cancel")] => {
            let order = Uuid::parse_str(id).map_err(|_| Failure::invalid())?;
            reservations::handle(
                req,
                env,
                ctx,
                settlement::Scope {
                    user,
                    tenant,
                    order,
                    request_id,
                },
                endpoint,
            )
            .await
        }
        ["orders", id, endpoint @ ("payments" | "fulfillment")] => {
            let order = Uuid::parse_str(id).map_err(|_| Failure::invalid())?;
            let target = if *endpoint == "payments" {
                settlement::Target::Payments
            } else {
                settlement::Target::Fulfillment
            };
            settlement::handle(
                req,
                env,
                ctx,
                settlement::Scope {
                    user,
                    tenant,
                    order,
                    request_id,
                },
                target,
            )
            .await
        }
        _ => Err(failure(StoreError::NotFound)),
    }
}
