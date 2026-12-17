//! Adaptador HTTP de 001; core de seguridad separado del runtime Worker.
use liveventas_contracts::ErrorCode;
pub mod security;

pub fn route(method: &str, path: &str) -> (u16, Option<ErrorCode>) {
    let allowed = match path {
        "/v1/health" | "/v1/auth/session" => "GET",
        "/v1/auth/signup" | "/v1/auth/confirm" | "/v1/auth/login" | "/v1/auth/refresh"
        | "/v1/auth/logout" => "POST",
        "/v1/tenants" => "GET, POST",
        _ => {
            let parts: Vec<_> = path.split('/').collect();
            match parts.as_slice() {
                ["", "v1", "tenants", id] if !id.is_empty() => "GET",
                ["", "v1", "tenants", id, "subscription"] if !id.is_empty() => "GET",
                ["", "v1", "tenants", id, "memberships"] if !id.is_empty() => "POST",
                _ => return (404, Some(ErrorCode::NotFound)),
            }
        }
    };
    if !allowed.split(", ").any(|allowed| method == allowed) {
        (405, Some(ErrorCode::MethodNotAllowed))
    } else {
        (200, None)
    }
}

#[cfg(all(feature = "worker", target_arch = "wasm32"))]
mod auth;
#[cfg(all(feature = "worker", target_arch = "wasm32"))]
mod http;
#[cfg(all(feature = "worker", target_arch = "wasm32"))]
mod tenants;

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
