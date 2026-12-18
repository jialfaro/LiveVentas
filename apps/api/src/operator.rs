use crate::{
    auth::body,
    http::{json, AppResult, Failure},
    tenants::{authorize, connect_local, key, subscription_dto},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use liveventas_application::{
    operator::{ActivatePeriod, OperatorStore, PaidPlan, Period},
    StoreError,
};
use liveventas_contracts::operator::{
    ActivateSubscriptionRequest, OperatorTenantList, OperatorTenantResponse, PaidPlanCode,
    SubscriptionPeriodList, SubscriptionPeriodResponse,
};
use liveventas_persistence::operator::PgOperator;
use uuid::Uuid;
use worker::{Context, Env, Method, Request, Response};

fn period_dto(period: Period) -> SubscriptionPeriodResponse {
    SubscriptionPeriodResponse {
        plan_code: period.plan_code,
        starts_at: period.starts_at,
        ends_at: period.ends_at,
        operator_id: period.operator_id,
        request_id: period.request_id,
    }
}

fn page(req: &Request) -> AppResult<(i64, Option<Vec<u8>>)> {
    let mut limit = None;
    let mut cursor = None;
    for (key, value) in req.url()?.query_pairs() {
        match key.as_ref() {
            "limit" if limit.is_none() => {
                limit = Some(
                    value
                        .parse::<i64>()
                        .ok()
                        .filter(|size| (1..=50).contains(size))
                        .ok_or_else(Failure::invalid)?,
                );
            }
            "cursor" if cursor.is_none() && matches!(value.len(), 22 | 36) => {
                cursor = Some(
                    URL_SAFE_NO_PAD
                        .decode(value.as_bytes())
                        .map_err(|_| Failure::invalid())?,
                );
            }
            _ => return Err(Failure::invalid()),
        }
    }
    Ok((limit.unwrap_or(20), cursor))
}

fn finish<T>(items: &mut Vec<T>, limit: i64, cursor: impl Fn(&T) -> String) -> Option<String> {
    let more = items.len() > limit as usize;
    items.truncate(limit as usize);
    items.last().filter(|_| more).map(cursor)
}

fn period_cursor(bytes: &[u8]) -> AppResult<&str> {
    const UTC: &[u8] = b"dddd-dd-ddTdd:dd:dd.ddddddZ";
    if bytes.len() != UTC.len()
        || !bytes.iter().zip(UTC).all(|(&byte, &shape)| {
            if shape == b'd' {
                byte.is_ascii_digit()
            } else {
                byte == shape
            }
        })
    {
        return Err(Failure::invalid());
    }
    std::str::from_utf8(bytes).map_err(|_| Failure::invalid())
}

pub async fn handle(
    req: &mut Request,
    env: &Env,
    ctx: &Context,
    request_id: Uuid,
) -> AppResult<Response> {
    // La compilación de producción requiere el gate MFA de T012-B.
    if !cfg!(feature = "local-development") {
        return Err(Failure::unavailable());
    }
    let user = authorize(req, env).await?;
    let mut client =
        connect_local(env, ctx, "OPERATOR_DATABASE_URL", "liveventas_operator").await?;
    let mut store = PgOperator(&mut client);
    let path = req.path();
    if path == "/v1/operator/tenants" {
        let (limit, cursor) = page(req)?;
        let after = cursor
            .as_deref()
            .map(Uuid::from_slice)
            .transpose()
            .map_err(|_| Failure::invalid())?
            .unwrap_or(Uuid::nil());
        let mut shops = store.list_tenants(user, after, limit + 1).await?;
        let next_cursor = finish(&mut shops, limit, |shop| {
            URL_SAFE_NO_PAD.encode(shop.usage.tenant_id)
        });
        let items = shops
            .into_iter()
            .map(|shop| OperatorTenantResponse {
                name: shop.name,
                usage: subscription_dto(shop.usage),
            })
            .collect();
        return json(&OperatorTenantList { items, next_cursor }, 200);
    }
    let tenant = path
        .split('/')
        .nth(4)
        .and_then(|part| Uuid::parse_str(part).ok())
        .ok_or_else(Failure::invalid)?;
    if req.method() == Method::Get {
        let (limit, cursor) = page(req)?;
        let before = cursor.as_deref().map(period_cursor).transpose()?;
        let mut periods = store.history(user, tenant, before, limit + 1).await?;
        let next_cursor = finish(&mut periods, limit, |period| {
            URL_SAFE_NO_PAD.encode(&period.starts_at)
        });
        let items = periods.into_iter().map(period_dto).collect();
        return json(&SubscriptionPeriodList { items, next_cursor }, 200);
    }
    let key = key(req)?;
    let input: ActivateSubscriptionRequest = body(req).await?;
    if !input.external_payment_verified {
        return Err(StoreError::Invalid.into());
    }
    let plan = match input.plan_code {
        PaidPlanCode::Pro => PaidPlan::Pro,
        PaidPlanCode::Business => PaidPlan::Business,
    };
    let period = store
        .activate(ActivatePeriod {
            user,
            tenant,
            plan,
            key,
            request_id,
        })
        .await?;
    json(&period_dto(period), 201)
}
