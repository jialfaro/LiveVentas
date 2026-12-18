//! Adaptador HTTP; core de seguridad separado del runtime Worker.
use liveventas_contracts::ErrorCode;
pub mod security;

fn allowed_methods(path: &str) -> Option<&'static str> {
    Some(match path {
        "/v1/health" | "/v1/auth/session" => "GET",
        "/v1/auth/signup" | "/v1/auth/confirm" | "/v1/auth/login" | "/v1/auth/refresh"
        | "/v1/auth/logout" => "POST",
        "/v1/tenants" => "GET, POST",
        "/v1/operator/tenants" => "GET",
        "/v1/operator/session" => "GET",
        "/v1/operator/mfa" => "POST",
        _ => {
            let parts: Vec<_> = path.split('/').collect();
            match parts.as_slice() {
                ["", "v1", "operator", "tenants", id, "subscriptions"] if !id.is_empty() => {
                    "GET, POST"
                }
                ["", "v1", "tenants", id] if !id.is_empty() => "GET",
                ["", "v1", "tenants", id, "subscription"] if !id.is_empty() => "GET",
                ["", "v1", "tenants", id, "memberships"] if !id.is_empty() => "POST",
                ["", "v1", "tenants", id, "products"] if !id.is_empty() => "POST",
                ["", "v1", "tenants", id, "products", product, "variants"]
                    if !id.is_empty() && !product.is_empty() =>
                {
                    "POST"
                }
                ["", "v1", "tenants", id, "variants"] if !id.is_empty() => "GET",
                ["", "v1", "tenants", id, "customers"] if !id.is_empty() => "GET, POST",
                ["", "v1", "tenants", id, "live-sessions"] if !id.is_empty() => "GET, POST",
                ["", "v1", "tenants", id, "orders"] if !id.is_empty() => "GET, POST",
                ["", "v1", "tenants", id, "dashboard"] if !id.is_empty() => "GET",
                ["", "v1", "tenants", id, "orders", order]
                    if !id.is_empty() && !order.is_empty() =>
                {
                    "GET"
                }
                ["", "v1", "tenants", id, "orders", order, "payments" | "fulfillment" | "refunds"]
                    if !id.is_empty() && !order.is_empty() =>
                {
                    "GET, POST"
                }
                ["", "v1", "tenants", id, "orders", order, "confirm" | "cancel"]
                    if !id.is_empty() && !order.is_empty() =>
                {
                    "POST"
                }
                ["", "v1", "tenants", id, "reservation-settings"] if !id.is_empty() => "GET, PATCH",
                ["", "v1", "tenants", id, "live-sessions", session, "close"]
                    if !id.is_empty() && !session.is_empty() =>
                {
                    "POST"
                }
                ["", "v1", "tenants", id, "variants", variant]
                | ["", "v1", "tenants", id, "variants", variant, "price"]
                    if !id.is_empty() && !variant.is_empty() =>
                {
                    "PATCH"
                }
                ["", "v1", "tenants", id, "variants", variant, "adjustments"]
                    if !id.is_empty() && !variant.is_empty() =>
                {
                    "POST"
                }
                ["", "v1", "tenants", id, "variants", variant, "movements"]
                    if !id.is_empty() && !variant.is_empty() =>
                {
                    "GET"
                }
                _ => return None,
            }
        }
    })
}

pub fn route(method: &str, path: &str) -> (u16, Option<ErrorCode>) {
    let Some(allowed) = allowed_methods(path) else {
        return (404, Some(ErrorCode::NotFound));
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
mod catalog;
#[cfg(all(feature = "worker", target_arch = "wasm32"))]
mod http;
#[cfg(all(feature = "worker", target_arch = "wasm32"))]
mod live;
#[cfg(all(feature = "worker", target_arch = "wasm32"))]
mod operator;
#[cfg(all(feature = "worker", target_arch = "wasm32"))]
mod sales;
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
    fn catalog_routes_match_only_documented_methods() {
        for (verb, suffix) in [
            ("POST", "/products"),
            ("POST", "/products/product/variants"),
            ("GET", "/variants"),
            ("PATCH", "/variants/variant"),
            ("POST", "/variants/variant/adjustments"),
            ("GET", "/variants/variant/movements"),
        ] {
            let path = format!("/v1/tenants/tenant{suffix}");
            assert_eq!(route(verb, &path), (200, None));
            assert_eq!(
                route("DELETE", &path),
                (405, Some(ErrorCode::MethodNotAllowed))
            );
        }
        assert_eq!(
            route("GET", "/v1/tenants/tenant/variants//movements"),
            (404, Some(ErrorCode::NotFound))
        );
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
