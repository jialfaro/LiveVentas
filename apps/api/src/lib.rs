//! Adaptador HTTP de 001. Sin Auth ni persistencia hasta superar el spike DB.
use liveventas_contracts::ErrorCode;

pub fn route(method: &str, path: &str) -> (u16, Option<ErrorCode>) {
    if path != "/v1/health" {
        (404, Some(ErrorCode::NotFound))
    } else if method != "GET" {
        (405, Some(ErrorCode::MethodNotAllowed))
    } else {
        (200, None)
    }
}

#[cfg(all(feature = "worker", target_arch = "wasm32"))]
mod http {
    use liveventas_contracts::{ApiError, HealthResponse};
    use uuid::Uuid;
    use worker::{event, Context, Env, Request, Response, Result};

    #[event(fetch)]
    pub async fn fetch(req: Request, _env: Env, _ctx: Context) -> Result<Response> {
        let (status, error) = super::route(req.method().as_ref(), &req.path());
        let request_id = Uuid::new_v4();
        let mut response = match error {
            None => Response::from_json(&HealthResponse {
                status: "ok".into(),
            })?,
            Some(code) => Response::from_json(&ApiError {
                code,
                message: if status == 405 {
                    "Método no permitido"
                } else {
                    "Ruta no encontrada"
                }
                .into(),
                request_id,
            })?,
        }
        .with_status(status);
        response.headers_mut().set("Cache-Control", "no-store")?;
        response
            .headers_mut()
            .set("X-Request-Id", &request_id.to_string())?;
        response
            .headers_mut()
            .set("X-Content-Type-Options", "nosniff")?;
        if status == 405 {
            response.headers_mut().set("Allow", "GET")?;
        }
        Ok(response)
    }
}

#[cfg(test)]
mod tests {
    use super::route;
    use liveventas_contracts::ErrorCode;

    #[test]
    fn api_unknown_routes_never_succeed() {
        for path in ["/v1", "/v1/", "/v1/health/", "/v1/missing"] {
            assert_eq!(route("GET", path), (404, Some(ErrorCode::NotFound)));
        }
    }

    #[test]
    fn health_rejects_mutations() {
        for method in ["POST", "PUT", "PATCH", "DELETE", "OPTIONS"] {
            assert_eq!(
                route(method, "/v1/health"),
                (405, Some(ErrorCode::MethodNotAllowed))
            );
        }
        assert_eq!(route("GET", "/v1/health"), (200, None));
    }
}
