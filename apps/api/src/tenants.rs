use crate::{
    auth::{body, AuthConfig},
    http::{json, AppResult, Failure},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use liveventas_application::{AddSeller, StoreError, TenancyStore};
use liveventas_contracts::{
    AddSellerRequest, CreateTenantRequest, ErrorCode, MemberResponse, QuotaUsageResponse,
    SubscriptionResponse, SubscriptionUsageResponse, TenantList, TenantResponse,
};
use liveventas_domain::{
    billing::{QuotaUsage, SubscriptionUsage},
    Tenant, Uuid,
};
use liveventas_persistence::tenancy::PgTenancy;
use worker::{Context, Env, Method, Request, Response};

impl From<StoreError> for Failure {
    fn from(error: StoreError) -> Self {
        let (status, code, message) = match error {
            StoreError::NotFound => (404, ErrorCode::NotFound, "Recurso no encontrado"),
            StoreError::Forbidden => (
                403,
                ErrorCode::Forbidden,
                "No tienes permiso para esta operación",
            ),
            StoreError::Conflict => (
                409,
                ErrorCode::Conflict,
                "La operación entra en conflicto con un registro anterior",
            ),
            StoreError::ReservationPaymentExpired => (
                409,
                ErrorCode::Conflict,
                "La reserva venció. Si recibiste el pago, gestiónalo por fuera y crea otra reserva si queda stock",
            ),
            StoreError::Capacity => (
                409,
                ErrorCode::CapacityExceeded,
                "Tu plan alcanzó el límite de miembros",
            ),
            StoreError::Invalid => (
                422,
                ErrorCode::ValidationFailed,
                "Revisa los datos de la operación",
            ),
            StoreError::Unavailable => (
                503,
                ErrorCode::Unavailable,
                "Servicio no disponible temporalmente",
            ),
        };
        Self {
            status,
            code,
            message,
        }
    }
}
fn dto(tenant: Tenant) -> TenantResponse {
    TenantResponse {
        id: tenant.id,
        name: tenant.name,
        slug: tenant.slug,
        created_at: tenant.created_at,
        role: tenant.role,
    }
}
fn usage_dto(quota: QuotaUsage) -> QuotaUsageResponse {
    QuotaUsageResponse {
        used: quota.used(),
        limit: quota.limit(),
        remaining: quota.remaining(),
    }
}
pub(crate) fn subscription_dto(usage: SubscriptionUsage) -> SubscriptionUsageResponse {
    SubscriptionUsageResponse {
        tenant_id: usage.tenant_id,
        plan_code: usage.plan_code,
        price_minor: usage.price_minor,
        order_month_start: usage.order_month_start,
        variants: usage_dto(usage.variants),
        orders: usage_dto(usage.orders),
        members: usage_dto(usage.members),
    }
}
pub(crate) fn key(req: &Request) -> AppResult<Uuid> {
    Uuid::parse_str(
        &req.headers()
            .get("Idempotency-Key")?
            .ok_or_else(Failure::invalid)?,
    )
    .map_err(|_| Failure::invalid())
}

pub(crate) async fn authorize(req: &Request, env: &Env) -> AppResult<Uuid> {
    let auth = AuthConfig::load(req, env)?;
    // Solo UUID devuelto por Auth verificado; jamás headers/body/claims decodificados.
    let user = auth.user(req).await?;
    if req.method() != Method::Get {
        auth.csrf(req)?;
    }
    limit_user(env, "TENANCY_LIMITER", user).await?;
    Ok(user)
}

pub(crate) async fn limit_user(env: &Env, binding: &str, user: Uuid) -> AppResult<()> {
    if !env
        .rate_limiter(binding)?
        .limit(user.to_string())
        .await?
        .success
    {
        return Err(Failure {
            status: 429,
            code: ErrorCode::RateLimited,
            message: "Espera un momento antes de volver a intentar",
        });
    }
    Ok(())
}

pub(crate) async fn connect(
    env: &Env,
    ctx: &Context,
) -> AppResult<liveventas_persistence::PgClient> {
    if cfg!(feature = "local-development") {
        return connect_local(env, ctx, "DATABASE_URL", "liveventas_runtime").await;
    }
    let binding = env.hyperdrive("HYPERDRIVE")?;
    let config = binding
        .connection_string()
        .parse()
        .map_err(|_| Failure::unavailable())?;
    liveventas_persistence::connect_worker_tls(config, &binding.host(), binding.port(), ctx)
        .await
        .map_err(|_| Failure::unavailable())
}

pub(crate) async fn connect_local(
    env: &Env,
    ctx: &Context,
    secret: &str,
    role: &str,
) -> AppResult<liveventas_persistence::PgClient> {
    let config: liveventas_persistence::PgConfig = env
        .secret(secret)?
        .to_string()
        .parse()
        .map_err(|_| Failure::unavailable())?;
    let [liveventas_persistence::PgHost::Tcp(host)] = config.get_hosts() else {
        return Err(Failure::unavailable());
    };
    let [port] = config.get_ports() else {
        return Err(Failure::unavailable());
    };
    if host != "127.0.0.1" || ![54322, 54332].contains(port) || config.get_user() != Some(role) {
        return Err(Failure::unavailable());
    }
    let host = host.clone();
    let port = *port;
    liveventas_persistence::connect_worker_tls(config, &host, port, ctx)
        .await
        .map_err(|_| Failure::unavailable())
}

pub async fn handle(
    req: &mut Request,
    env: &Env,
    ctx: &Context,
    request_id: Uuid,
) -> AppResult<Response> {
    let user = authorize(req, env).await?;
    let mut client = connect(env, ctx).await?;
    let mut store = PgTenancy::new(&mut client);
    let path = req.path();
    if path == "/v1/tenants" {
        if req.method() == Method::Post {
            let key = key(req)?;
            let data: CreateTenantRequest = body(req).await?;
            let result = liveventas_application::onboard(
                &mut store,
                user,
                Uuid::new_v4(),
                &data.name,
                key,
                request_id,
            )
            .await?;
            return json(&dto(result), 201);
        }
        let url = req.url()?;
        let mut limit = None;
        let mut after = None;
        for (key, value) in url.query_pairs() {
            match key.as_ref() {
                "limit" if limit.is_none() => {
                    let value: i64 = value.parse().map_err(|_| Failure::invalid())?;
                    if !(1..=50).contains(&value) {
                        return Err(Failure::invalid());
                    }
                    limit = Some(value);
                }
                "cursor" if after.is_none() => {
                    let value = URL_SAFE_NO_PAD
                        .decode(value.as_bytes())
                        .map_err(|_| Failure::invalid())?;
                    after = Some(Uuid::from_slice(&value).map_err(|_| Failure::invalid())?);
                }
                _ => return Err(Failure::invalid()),
            }
        }
        let limit = limit.unwrap_or(20);
        let mut items = store
            .list(user, after.unwrap_or(Uuid::nil()), limit + 1)
            .await?;
        let more = items.len() > limit as usize;
        items.truncate(limit as usize);
        let next_cursor = if more {
            items
                .last()
                .map(|item| URL_SAFE_NO_PAD.encode(item.id.as_bytes()))
        } else {
            None
        };
        return json(
            &TenantList {
                items: items.into_iter().map(dto).collect(),
                next_cursor,
            },
            200,
        );
    }
    let parts: Vec<_> = path.split('/').collect();
    let tenant = Uuid::parse_str(parts[3]).map_err(|_| Failure::invalid())?;
    if parts.len() == 4 {
        return json(&dto(store.get(user, tenant).await?), 200);
    }
    if parts[4] == "subscription" {
        let url = req.url()?;
        let mut query = url.query_pairs();
        match query.next() {
            None => {}
            Some((key, value))
                if key == "include" && value == "usage" && query.next().is_none() =>
            {
                let usage = store.subscription_usage(user, tenant).await?;
                return json(&subscription_dto(usage), 200);
            }
            _ => return Err(Failure::invalid()),
        }
        let result = store.subscription(user, tenant).await?;
        return json(
            &SubscriptionResponse {
                tenant_id: result.tenant_id,
                plan_code: result.plan_code,
                price_minor: result.price_minor,
                max_members: result.max_members,
                active_members: result.active_members,
            },
            200,
        );
    }
    let key = key(req)?;
    let data: AddSellerRequest = body(req).await?;
    let result = store
        .add_seller(AddSeller {
            user,
            tenant,
            target: data.user_id,
            key,
            request_id,
        })
        .await?;
    json(
        &MemberResponse {
            tenant_id: result.tenant_id,
            user_id: result.user_id,
            role: "SELLER".into(),
        },
        201,
    )
}
