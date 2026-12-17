use crate::{
    auth::body,
    http::{json, AppResult, Failure},
    tenants::{authorize, connect, key},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use liveventas_application::{catalog::*, StoreError};
use liveventas_contracts::{catalog::*, ErrorCode};
use liveventas_domain::{
    catalog::{PriceMinor, ProductName, Sku, VariantLabel},
    inventory::AdjustmentReason,
    Uuid,
};
use liveventas_persistence::catalog::PgCatalog;
use worker::{Context, Env, Request, Response};

fn variant_dto(view: VariantView) -> VariantResponse {
    VariantResponse {
        id: view.id,
        product_id: view.product_id,
        product_name: view.product_name,
        sku: view.sku,
        size: view.size,
        color: view.color,
        price_minor: view.price_minor,
        active: view.active,
        on_hand: view.balance.on_hand(),
        reserved: view.balance.reserved(),
        available: view.balance.available(),
        created_at: view.created_at,
    }
}

fn movement_dto(view: MovementView) -> MovementResponse {
    MovementResponse {
        id: view.id,
        variant_id: view.variant_id,
        delta_on_hand: view.delta_on_hand,
        delta_reserved: 0,
        resulting_on_hand: view.balance.on_hand(),
        resulting_reserved: view.balance.reserved(),
        reason: view.reason,
        actor_id: view.actor_id,
        created_at: view.created_at,
    }
}

fn failure(error: StoreError) -> Failure {
    match error {
        StoreError::Capacity => Failure {
            status: 409,
            code: ErrorCode::CapacityExceeded,
            message: "Tu plan alcanzó el límite de variantes activas",
        },
        StoreError::Conflict => Failure {
            status: 409,
            code: ErrorCode::Conflict,
            message:
                "La operación no es compatible con el estado del catálogo o la solicitud anterior",
        },
        _ => error.into(),
    }
}

fn variant_input(data: CreateVariantRequest) -> AppResult<VariantInput> {
    let invalid = |_| failure(StoreError::Invalid);
    Ok(VariantInput {
        sku: Sku::new(&data.sku).map_err(invalid)?,
        size: VariantLabel::new(&data.size).map_err(invalid)?,
        color: VariantLabel::new(&data.color).map_err(invalid)?,
        price: PriceMinor::new(data.price_minor).map_err(invalid)?,
    })
}

fn uuid(value: &str) -> AppResult<Uuid> {
    Uuid::parse_str(value).map_err(|_| Failure::invalid())
}

fn search(req: &Request, variant_filters: bool) -> AppResult<VariantSearch> {
    let url = req.url()?;
    let mut limit = None;
    let mut after = None;
    let mut query = None;
    let mut active = None;
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "limit" if limit.is_none() => {
                let value = value.parse::<i64>().map_err(|_| Failure::invalid())?;
                if !(1..=50).contains(&value) {
                    return Err(Failure::invalid());
                }
                limit = Some(value);
            }
            "cursor" if after.is_none() && value.len() == 22 => {
                let value = URL_SAFE_NO_PAD
                    .decode(value.as_bytes())
                    .map_err(|_| Failure::invalid())?;
                after = Some(Uuid::from_slice(&value).map_err(|_| Failure::invalid())?);
            }
            "active" if variant_filters && active.is_none() => {
                active = Some(value.parse::<bool>().map_err(|_| Failure::invalid())?);
            }
            "q" if variant_filters && query.is_none() => {
                let value = value.trim();
                if value.chars().count() > 120 || value.chars().any(char::is_control) {
                    return Err(failure(StoreError::Invalid));
                }
                query = Some(value.to_owned());
            }
            _ => return Err(Failure::invalid()),
        }
    }
    Ok(VariantSearch {
        page: CatalogPage {
            after: after.unwrap_or(Uuid::nil()),
            limit: limit.unwrap_or(20) + 1,
        },
        active: active.unwrap_or(true),
        query: query.unwrap_or_default(),
    })
}

fn finish_page<T>(items: &mut Vec<T>, fetch_limit: i64, id: impl Fn(&T) -> Uuid) -> Option<String> {
    let size = (fetch_limit - 1) as usize;
    let has_more = items.len() > size;
    items.truncate(size);
    if has_more {
        items
            .last()
            .map(|item| URL_SAFE_NO_PAD.encode(id(item).as_bytes()))
    } else {
        None
    }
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
    let tenant = uuid(segments[3])?;
    let mut client = connect(env, ctx).await?;
    let mut store = PgCatalog::new(&mut client);
    let actor = |req: &Request| {
        Ok::<_, Failure>(CatalogActor {
            user,
            tenant,
            key: key(req)?,
            request_id,
        })
    };

    match &segments[4..] {
        ["products"] => {
            let actor = actor(req)?;
            let data: CreateProductRequest = body(req).await?;
            let name = ProductName::new(&data.name).map_err(|_| failure(StoreError::Invalid))?;
            let view = store
                .create_variant(CreateVariant {
                    actor,
                    id: Uuid::new_v4(),
                    product: ProductTarget::New {
                        id: Uuid::new_v4(),
                        name,
                    },
                    input: variant_input(data.variant)?,
                })
                .await
                .map_err(failure)?;
            json(&variant_dto(view), 201)
        }
        ["products", product, "variants"] => {
            let actor = actor(req)?;
            let product = ProductTarget::Existing { id: uuid(product)? };
            let data = body(req).await?;
            let view = store
                .create_variant(CreateVariant {
                    actor,
                    id: Uuid::new_v4(),
                    product,
                    input: variant_input(data)?,
                })
                .await
                .map_err(failure)?;
            json(&variant_dto(view), 201)
        }
        ["variants"] => {
            let search = search(req, true)?;
            let limit = search.page.limit;
            let mut page = store
                .list_variants(user, tenant, search)
                .await
                .map_err(failure)?;
            let next_cursor = finish_page(&mut page.items, limit, |view| view.id);
            json(
                &VariantList {
                    items: page.items.into_iter().map(variant_dto).collect(),
                    next_cursor,
                    active_variants: page.active_variants,
                    max_variants: page.max_variants,
                },
                200,
            )
        }
        ["variants", variant] => {
            let actor = actor(req)?;
            let variant = uuid(variant)?;
            let data: SetVariantActiveRequest = body(req).await?;
            let view = store
                .set_active(SetVariantActive {
                    actor,
                    variant,
                    active: data.active,
                })
                .await
                .map_err(failure)?;
            json(&variant_dto(view), 200)
        }
        ["variants", variant, "adjustments"] => {
            let actor = actor(req)?;
            let variant = uuid(variant)?;
            let data: AdjustStockRequest = body(req).await?;
            let reason =
                AdjustmentReason::new(&data.reason).map_err(|_| failure(StoreError::Invalid))?;
            let view = store
                .adjust_stock(AdjustStock {
                    actor,
                    variant,
                    id: Uuid::new_v4(),
                    delta: data.delta_on_hand,
                    reason,
                })
                .await
                .map_err(failure)?;
            json(&movement_dto(view), 201)
        }
        ["variants", variant, "movements"] => {
            let variant = uuid(variant)?;
            let page = search(req, false)?.page;
            let limit = page.limit;
            let mut items = store
                .list_movements(user, tenant, variant, page)
                .await
                .map_err(failure)?;
            let next_cursor = finish_page(&mut items, limit, |view| view.id);
            json(
                &MovementList {
                    items: items.into_iter().map(movement_dto).collect(),
                    next_cursor,
                },
                200,
            )
        }
        _ => Err(failure(StoreError::NotFound)),
    }
}
