use liveventas_contracts::{ApiError, ErrorCode, HealthResponse};
use serde::Serialize;
use uuid::Uuid;
use worker::{event, Context, Env, Request, Response};

pub struct Failure {
    pub status: u16,
    pub code: ErrorCode,
    pub message: &'static str,
}
impl Failure {
    pub fn invalid() -> Self {
        Self {
            status: 400,
            code: ErrorCode::InvalidRequest,
            message: "Solicitud inválida",
        }
    }
    pub fn unauthorized() -> Self {
        Self {
            status: 401,
            code: ErrorCode::Unauthenticated,
            message: "Inicia sesión nuevamente",
        }
    }
    pub fn unavailable() -> Self {
        Self {
            status: 503,
            code: ErrorCode::Unavailable,
            message: "Servicio no disponible temporalmente",
        }
    }
    pub fn csrf() -> Self {
        Self {
            status: 403,
            code: ErrorCode::CsrfRejected,
            message: "Actualiza la página y vuelve a intentarlo",
        }
    }
}
impl From<worker::Error> for Failure {
    fn from(_: worker::Error) -> Self {
        Self::unavailable()
    }
}
pub type AppResult<T> = std::result::Result<T, Failure>;

pub fn json<T: Serialize>(value: &T, status: u16) -> AppResult<Response> {
    Ok(Response::from_json(value)?.with_status(status))
}
pub fn error_response(error: Failure, request_id: Uuid) -> worker::Result<Response> {
    Ok(Response::from_json(&ApiError {
        code: error.code,
        message: error.message.into(),
        request_id,
    })?
    .with_status(error.status))
}

#[event(fetch)]
pub async fn fetch(mut req: Request, env: Env, ctx: Context) -> worker::Result<Response> {
    let request_id = Uuid::new_v4();
    let (status, code) = super::route(req.method().as_ref(), &req.path());
    let mut response = if let Some(code) = code {
        error_response(
            Failure {
                status,
                code,
                message: if status == 405 {
                    "Método no permitido"
                } else {
                    "Ruta no encontrada"
                },
            },
            request_id,
        )?
    } else if req.path() == "/v1/health" {
        Response::from_json(&HealthResponse {
            status: "ok".into(),
        })?
    } else {
        let result = if req.path().starts_with("/v1/tenants") {
            super::tenants::handle(&mut req, &env, &ctx, request_id).await
        } else {
            super::auth::handle(&mut req, &env, request_id).await
        };
        match result {
            Ok(response) => response,
            Err(error) => error_response(error, request_id)?,
        }
    };
    response.headers_mut().set("Cache-Control", "no-store")?;
    response
        .headers_mut()
        .set("X-Request-Id", &request_id.to_string())?;
    response
        .headers_mut()
        .set("X-Content-Type-Options", "nosniff")?;
    response
        .headers_mut()
        .set("Referrer-Policy", "no-referrer")?;
    if status == 405 {
        let allow = if req.path() == "/v1/tenants" {
            "GET, POST"
        } else if req.path().ends_with("/session")
            || req.path().ends_with("/health")
            || (req.path().starts_with("/v1/tenants/") && !req.path().ends_with("/memberships"))
        {
            "GET"
        } else {
            "POST"
        };
        response.headers_mut().set("Allow", allow)?;
    }
    Ok(response)
}
