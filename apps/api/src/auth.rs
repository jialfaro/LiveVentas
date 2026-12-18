//! BFF Auth REST. Cookies y credenciales nunca se serializan en DTO públicos.
use crate::{
    http::{json, AppResult, Failure},
    security,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use futures_util::StreamExt;
use liveventas_contracts::{
    ConfirmEmail, Credentials, ErrorCode, MessageResponse, SessionResponse,
};
use liveventas_persistence::operator::OperatorAccess;
use serde::de::DeserializeOwned;
use serde_json::{json as value, Value};
use uuid::Uuid;
use worker::{Env, Fetch, Headers, Method, Request, RequestInit, RequestRedirect, Response};

const ACCESS: &str = "__Host-lv_access";
const REFRESH: &str = "__Host-lv_refresh";
const CSRF: &str = "__Host-lv_csrf";
const WEEK: u64 = 604800;

fn secret(env: &Env, name: &str) -> AppResult<String> {
    Ok(env.secret(name)?.to_string())
}
fn nonce() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}
fn credential(req: &Request, name: &str) -> AppResult<Option<String>> {
    security::cookie(req.headers().get("Cookie")?.as_deref(), name).map_err(|_| Failure::invalid())
}
fn add_cookie(response: &mut Response, name: &str, value: &str, age: u64) -> AppResult<()> {
    let header = security::set_cookie(name, value, age).map_err(|_| Failure::unavailable())?;
    response.headers_mut().append("Set-Cookie", &header)?;
    Ok(())
}

pub struct AuthConfig {
    pub origin: String,
    secret: String,
    url: String,
    key: String,
}

pub struct OperatorIdentity {
    pub user: Uuid,
    session: Uuid,
    aal2: bool,
    access: String,
    factors: Vec<Uuid>,
}

impl OperatorIdentity {
    fn proof(&self, grant: OperatorAccess) -> security::OperatorProof {
        security::OperatorProof {
            user: self.user,
            session: self.session,
            factor: grant.factor,
            revision: grant.revision,
        }
    }

    fn has_factor(&self, grant: OperatorAccess) -> bool {
        self.factors.contains(&grant.factor)
    }
}

fn confirmed_user(user: &Value) -> AppResult<Uuid> {
    if !user["email_confirmed_at"].is_string() {
        return Err(Failure::unauthorized());
    }
    Uuid::parse_str(user["id"].as_str().ok_or_else(Failure::unavailable)?)
        .map_err(|_| Failure::unavailable())
}

impl AuthConfig {
    pub fn load(req: &Request, env: &Env) -> AppResult<Self> {
        let origin = env.var("APP_ORIGIN")?.to_string();
        let parsed = worker::Url::parse(&origin).map_err(|_| Failure::unavailable())?;
        if parsed.scheme() != "https"
            || parsed.origin().ascii_serialization() != origin
            || req.url()?.origin().ascii_serialization() != origin
        {
            return Err(Failure::csrf());
        }
        if req.headers().get("Sec-Fetch-Site")?.as_deref() == Some("cross-site") {
            return Err(Failure::csrf());
        }
        let url = env.var("SUPABASE_URL")?.to_string();
        let parsed = worker::Url::parse(&url).map_err(|_| Failure::unavailable())?;
        let local = cfg!(feature = "local-development")
            && parsed.scheme() == "http"
            && parsed.host_str() == Some("127.0.0.1");
        if (parsed.scheme() != "https" && !local)
            || parsed.origin().ascii_serialization() != url
            || !parsed.username().is_empty()
            || parsed.password().is_some()
        {
            return Err(Failure::unavailable());
        }
        let key = secret(env, "SUPABASE_PUBLISHABLE_KEY")?;
        let secret = secret(env, "CSRF_SECRET")?;
        if security::csrf_token(&secret, &nonce()).is_none() {
            return Err(Failure::unavailable());
        }
        if !key.starts_with("sb_publishable_") {
            return Err(Failure::unavailable());
        }
        Ok(Self {
            origin,
            secret,
            url,
            key,
        })
    }

    pub fn csrf(&self, req: &Request) -> AppResult<String> {
        let nonce = credential(req, CSRF)?.ok_or_else(Failure::csrf)?;
        let token = req
            .headers()
            .get("X-CSRF-Token")?
            .ok_or_else(Failure::csrf)?;
        let origin = req.headers().get("Origin")?;
        if !security::verify_csrf(
            &self.secret,
            &nonce,
            &token,
            origin.as_deref(),
            &self.origin,
        ) {
            return Err(Failure::csrf());
        }
        Ok(nonce)
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
        access: Option<&str>,
    ) -> AppResult<Value> {
        let controller = worker::AbortController::default();
        let signal = controller.signal();
        let operation = Box::pin(self.call_inner(method, path, body, access, &signal));
        let timeout = Box::pin(worker::Delay::from(std::time::Duration::from_secs(10)));
        let result = match futures_util::future::select(operation, timeout).await {
            futures_util::future::Either::Left((result, _)) => result,
            futures_util::future::Either::Right((_, pending)) => {
                controller.abort();
                drop(pending);
                Err(Failure::unavailable())
            }
        };
        result
    }

    async fn call_inner(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
        access: Option<&str>,
        signal: &worker::AbortSignal,
    ) -> AppResult<Value> {
        let headers = Headers::new();
        headers.set("apikey", &self.key)?;
        headers.set("Content-Type", "application/json")?;
        headers.set("Cache-Control", "no-store")?;
        if let Some(token) = access {
            headers.set("Authorization", &format!("Bearer {token}"))?;
        }
        let mut init = RequestInit::new();
        // Manual: no seguir redirects ni reenviar credenciales a otro destino.
        // redirect=error no está disponible en todos los runtimes workerd locales.
        init.with_method(method)
            .with_headers(headers)
            .with_redirect(RequestRedirect::Manual)
            .with_cache(worker::CacheMode::NoStore);
        if let Some(body) = body {
            init.with_body(Some(body.to_string().into()));
        }
        let request = Request::new_with_init(&format!("{}/auth/v1{path}", self.url), &init)
            .map_err(|_| Failure {
                status: 503,
                code: ErrorCode::Unavailable,
                message: "No se pudo preparar la solicitud Auth",
            })?;
        let mut response = Fetch::Request(request)
            .send_with_signal(signal)
            .await
            .map_err(|_| Failure {
                status: 503,
                code: ErrorCode::Unavailable,
                message: "No se pudo contactar al servicio Auth",
            })?;
        let status = response.status_code();
        if status == 429 {
            return Err(Failure {
                status: 429,
                code: ErrorCode::RateLimited,
                message: "Espera un momento antes de volver a intentar",
            });
        }
        if status >= 500 || (300..400).contains(&status) {
            return Err(Failure {
                status: 503,
                code: ErrorCode::Unavailable,
                message: "Auth no pudo procesar la solicitud",
            });
        }
        if !(200..300).contains(&status) {
            return Err(Failure::unauthorized());
        }
        if status == 204 {
            return Ok(Value::Null);
        }
        if !response
            .headers()
            .get("Content-Type")?
            .unwrap_or_default()
            .starts_with("application/json")
        {
            return Err(Failure::unavailable());
        }
        let mut stream = response.stream()?;
        let mut bytes = Vec::new();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            if bytes.len() + chunk.len() > 65536 {
                return Err(Failure::unavailable());
            }
            bytes.extend(chunk);
        }
        serde_json::from_slice(&bytes).map_err(|_| Failure::unavailable())
    }

    pub async fn user(&self, req: &Request) -> AppResult<Uuid> {
        let access = credential(req, ACCESS)?
            .filter(|v| !v.is_empty())
            .ok_or_else(Failure::unauthorized)?;
        self.user_token(&access).await
    }
    async fn user_token(&self, access: &str) -> AppResult<Uuid> {
        let user = self.call(Method::Get, "/user", None, Some(access)).await?;
        confirmed_user(&user)
    }

    pub async fn operator_identity(&self, req: &Request) -> AppResult<OperatorIdentity> {
        self.operator_token(credential(req, ACCESS)?.ok_or_else(Failure::unauthorized)?)
            .await
    }

    async fn operator_token(&self, access: String) -> AppResult<OperatorIdentity> {
        // Leer claims solo después de que Auth valide este mismo token.
        let user = self.call(Method::Get, "/user", None, Some(&access)).await?;
        let id = confirmed_user(&user)?;
        let payload = access.split('.').nth(1).ok_or_else(Failure::unauthorized)?;
        let bytes = URL_SAFE_NO_PAD
            .decode(payload)
            .map_err(|_| Failure::unauthorized())?;
        let claims: Value = serde_json::from_slice(&bytes).map_err(|_| Failure::unauthorized())?;
        if claims["sub"].as_str() != Some(id.to_string().as_str()) {
            return Err(Failure::unauthorized());
        }
        let session = claims["session_id"]
            .as_str()
            .and_then(|id| Uuid::parse_str(id).ok())
            .filter(|id| !id.is_nil())
            .ok_or_else(Failure::unauthorized)?;
        let factors = user["factors"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|factor| factor["factor_type"] == "totp" && factor["status"] == "verified")
            .filter_map(|factor| Uuid::parse_str(factor["id"].as_str()?).ok())
            .collect();
        Ok(OperatorIdentity {
            user: id,
            session,
            aal2: claims["aal"] == "aal2",
            access,
            factors,
        })
    }

    pub fn operator_verified(
        &self,
        req: &Request,
        identity: &OperatorIdentity,
        grant: OperatorAccess,
    ) -> AppResult<bool> {
        if !identity.has_factor(grant) {
            return Err(liveventas_application::StoreError::Forbidden.into());
        }
        let now = worker::Date::now().as_millis() / 1000;
        let token = credential(req, security::OPERATOR_COOKIE)?;
        Ok(identity.aal2
            && token.is_some_and(|token| identity.proof(grant).verify(&self.secret, now, &token)))
    }

    pub async fn verify_operator(
        &self,
        identity: OperatorIdentity,
        grant: OperatorAccess,
        code: &str,
        n: &str,
    ) -> AppResult<Response> {
        if !identity.has_factor(grant) {
            return Err(liveventas_application::StoreError::Forbidden.into());
        }
        if code.len() != 6 || !code.bytes().all(|digit| digit.is_ascii_digit()) {
            return Err(Failure::invalid());
        }
        let factor = grant.factor;
        let challenge = self
            .call(
                Method::Post,
                &format!("/factors/{factor}/challenge"),
                Some(value!({})),
                Some(&identity.access),
            )
            .await?;
        let challenge = challenge["id"]
            .as_str()
            .and_then(|id| Uuid::parse_str(id).ok())
            .ok_or_else(Failure::unavailable)?;
        let tokens = self
            .call(
                Method::Post,
                &format!("/factors/{factor}/verify"),
                Some(value!({"challenge_id": challenge, "code": code})),
                Some(&identity.access),
            )
            .await
            .map_err(|error| {
                if error.status == 401 {
                    Failure {
                        status: 422,
                        code: ErrorCode::ValidationFailed,
                        message: "El código es incorrecto o venció",
                    }
                } else {
                    error
                }
            })?;
        let access = tokens["access_token"]
            .as_str()
            .ok_or_else(Failure::unavailable)?;
        let verified = self.operator_token(access.to_owned()).await?;
        if verified.user != identity.user
            || verified.session != identity.session
            || !verified.aal2
            || !verified.has_factor(grant)
        {
            return Err(Failure::unauthorized());
        }
        let now = worker::Date::now().as_millis() / 1000;
        let proof = verified
            .proof(grant)
            .issue(&self.secret, now)
            .ok_or_else(Failure::unavailable)?;
        let mut response = self.establish_verified(&tokens, n, verified.user)?;
        add_cookie(
            &mut response,
            security::OPERATOR_COOKIE,
            &proof,
            security::OPERATOR_MFA_AGE,
        )?;
        Ok(response)
    }
    async fn session(&self, req: &Request, request_id: Uuid) -> AppResult<Response> {
        let current_nonce = credential(req, CSRF)?
            .filter(|value| security::csrf_token(&self.secret, value).is_some());
        let n = current_nonce.clone().unwrap_or_else(nonce);
        let token = security::csrf_token(&self.secret, &n).ok_or_else(Failure::unavailable)?;
        let has_credential =
            credential(req, ACCESS)?.is_some() || credential(req, REFRESH)?.is_some();
        let mut response = if has_credential {
            match self.user(req).await {
                Ok(id) => json(
                    &SessionResponse {
                        authenticated: true,
                        user_id: Some(id),
                        csrf_token: token.clone(),
                    },
                    200,
                )?,
                Err(error) => crate::http::error_response(error, request_id)?,
            }
        } else {
            json(
                &SessionResponse {
                    authenticated: false,
                    user_id: None,
                    csrf_token: token.clone(),
                },
                200,
            )?
        };
        response.headers_mut().set("X-CSRF-Token", &token)?;
        if current_nonce.is_none() {
            add_cookie(&mut response, CSRF, &n, WEEK)?;
        }
        Ok(response)
    }

    async fn establish(&self, tokens: Value, n: &str) -> AppResult<Response> {
        let access = tokens["access_token"]
            .as_str()
            .ok_or_else(Failure::unavailable)?;
        let id = self.user_token(access).await?;
        self.establish_verified(&tokens, n, id)
    }

    fn establish_verified(&self, tokens: &Value, n: &str, id: Uuid) -> AppResult<Response> {
        let access = tokens["access_token"]
            .as_str()
            .ok_or_else(Failure::unavailable)?;
        let refresh = tokens["refresh_token"]
            .as_str()
            .ok_or_else(Failure::unavailable)?;
        let expiry = tokens["expires_in"]
            .as_u64()
            .filter(|v| (1..=3600).contains(v))
            .ok_or_else(Failure::unavailable)?;
        let csrf = security::csrf_token(&self.secret, n).ok_or_else(Failure::unavailable)?;
        let mut response = json(
            &SessionResponse {
                authenticated: true,
                user_id: Some(id),
                csrf_token: csrf.clone(),
            },
            200,
        )?;
        add_cookie(&mut response, ACCESS, access, expiry)?;
        add_cookie(&mut response, REFRESH, refresh, WEEK)?;
        add_cookie(&mut response, CSRF, n, WEEK)?;
        response.headers_mut().set("X-CSRF-Token", &csrf)?;
        Ok(response)
    }
}

pub async fn body<T: DeserializeOwned>(req: &mut Request) -> AppResult<T> {
    if req
        .headers()
        .get("Content-Type")?
        .as_deref()
        .and_then(|v| v.split(';').next())
        != Some("application/json")
    {
        return Err(Failure::invalid());
    }
    let mut stream = req.stream().map_err(|_| Failure::invalid())?;
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| Failure::invalid())?;
        if bytes.len() + chunk.len() > 4096 {
            return Err(Failure::invalid());
        }
        bytes.extend(chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| Failure::invalid())
}
fn email(value: &str) -> AppResult<String> {
    let email = value.trim().to_ascii_lowercase();
    let Some((local, domain)) = email.split_once('@') else {
        return Err(Failure::invalid());
    };
    if email.len() > 254
        || local.is_empty()
        || !domain.contains('.')
        || domain.contains('@')
        || !email.is_ascii()
        || email
            .bytes()
            .any(|b| b.is_ascii_whitespace() || b.is_ascii_control())
    {
        return Err(Failure::invalid());
    }
    Ok(email)
}

pub async fn handle(req: &mut Request, env: &Env, request_id: Uuid) -> AppResult<Response> {
    let config = AuthConfig::load(req, env)?;
    if req.path() == "/v1/auth/session" {
        return config.session(req, request_id).await;
    }
    let n = config.csrf(req)?;
    let ip = req
        .headers()
        .get("CF-Connecting-IP")?
        .unwrap_or_else(|| "loopback".into());
    let hash = sha2::Sha256::digest(ip.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let key = security::csrf_token(&config.secret, &hash).ok_or_else(Failure::unavailable)?;
    let limiter = env.rate_limiter("AUTH_LIMITER").map_err(|_| Failure {
        status: 503,
        code: ErrorCode::Unavailable,
        message: "Control de solicitudes no configurado",
    })?;
    let limit = limiter.limit(key).await.map_err(|_| Failure {
        status: 503,
        code: ErrorCode::Unavailable,
        message: "Control de solicitudes no disponible",
    })?;
    if !limit.success {
        return Err(Failure {
            status: 429,
            code: ErrorCode::RateLimited,
            message: "Espera un momento antes de volver a intentar",
        });
    }
    match req.path().as_str() {
        "/v1/auth/signup" | "/v1/auth/login" => {
            let data: Credentials = body(req).await?;
            let email = email(&data.email)?;
            if !(12..=128).contains(&data.password.len()) {
                return Err(Failure::invalid());
            }
            let signup = req.path().ends_with("/signup");
            let result = config
                .call(
                    Method::Post,
                    if signup {
                        "/signup"
                    } else {
                        "/token?grant_type=password"
                    },
                    Some(value!({ "email": email, "password": data.password })),
                    None,
                )
                .await;
            if signup {
                // Respuesta uniforme incluso si la cuenta ya existe. Nunca sesión automática.
                if let Err(error) = result {
                    if error.status != 401 {
                        return Err(error);
                    }
                }
                json(
                    &MessageResponse {
                        message: "Revisa tu correo para confirmar el registro".into(),
                    },
                    202,
                )
            } else {
                config.establish(result?, &nonce()).await
            }
        }
        "/v1/auth/confirm" => {
            let data: ConfirmEmail = body(req).await?;
            if !(6..=8).contains(&data.code.len()) || !data.code.bytes().all(|b| b.is_ascii_digit())
            {
                return Err(Failure::invalid());
            }
            let result = config.call(Method::Post, "/verify", Some(value!({"email": email(&data.email)?, "token": data.code, "type": "signup"})), None).await?;
            config.establish(result, &nonce()).await
        }
        "/v1/auth/refresh" => {
            let token = credential(req, REFRESH)?
                .filter(|v| !v.is_empty())
                .ok_or_else(Failure::unauthorized)?;
            let result = config
                .call(
                    Method::Post,
                    "/token?grant_type=refresh_token",
                    Some(value!({"refresh_token": token})),
                    None,
                )
                .await?;
            config.establish(result, &n).await
        }
        "/v1/auth/logout" => {
            let result = async {
                let access = match credential(req, ACCESS)?.filter(|v| !v.is_empty()) {
                    Some(token) if config.user_token(&token).await.is_ok() => token,
                    _ => {
                        let token = credential(req, REFRESH)?
                            .filter(|v| !v.is_empty())
                            .ok_or_else(Failure::unauthorized)?;
                        let result = config
                            .call(
                                Method::Post,
                                "/token?grant_type=refresh_token",
                                Some(value!({"refresh_token": token})),
                                None,
                            )
                            .await?;
                        result["access_token"]
                            .as_str()
                            .ok_or_else(Failure::unavailable)?
                            .to_owned()
                    }
                };
                config
                    .call(Method::Post, "/logout?scope=local", None, Some(&access))
                    .await?;
                json(
                    &MessageResponse {
                        message: "Sesión cerrada".into(),
                    },
                    200,
                )
            }
            .await;
            let mut response = match result {
                Ok(r) => r,
                Err(e) => crate::http::error_response(e, request_id)?,
            };
            for name in [ACCESS, REFRESH, CSRF, security::OPERATOR_COOKIE] {
                add_cookie(&mut response, name, "", 0)?;
            }
            Ok(response)
        }
        _ => Err(Failure::invalid()),
    }
}

use sha2::Digest;
