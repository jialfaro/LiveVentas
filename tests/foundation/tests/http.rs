//! Integración real: falla si Wrangler no está disponible en 127.0.0.1:8788.
use liveventas_contracts::{ApiError, ErrorCode, HealthResponse};
use std::process::Command;

#[test]
fn json_api_and_spa_share_origin_without_html_api_fallback() {
    for (method, path, navigate, status) in [
        ("GET", "/v1/health", false, 200),
        ("GET", "/v1/health", true, 200),
        ("POST", "/v1/health", true, 405),
        ("GET", "/v1", true, 404),
        ("GET", "/v1/", true, 404),
        ("GET", "/v1/missing", false, 404),
        ("GET", "/v1/missing", true, 404),
        ("GET", "/v1/operator/tenants", true, 503),
        (
            "POST",
            "/v1/operator/tenants/20000000-0000-4000-8000-000000000001/subscriptions",
            false,
            503,
        ),
        ("GET", "/", true, 200),
        ("GET", "/admin", true, 200),
        ("GET", "/fundamentos", true, 200),
        ("GET", "/login", true, 200),
        ("GET", "/registro", true, 200),
        ("GET", "/onboarding", true, 200),
        ("GET", "/tiendas", true, 200),
        (
            "GET",
            "/tiendas/20000000-0000-4000-8000-000000000001",
            true,
            200,
        ),
        (
            "GET",
            "/tiendas/20000000-0000-4000-8000-000000000001/catalogo",
            true,
            200,
        ),
        (
            "GET",
            "/tiendas/20000000-0000-4000-8000-000000000001/clientes",
            true,
            200,
        ),
        (
            "GET",
            "/tiendas/20000000-0000-4000-8000-000000000001/ventas",
            true,
            200,
        ),
    ] {
        let mut request = Command::new("curl");
        request.args([
            "--disable",
            "--silent",
            "--show-error",
            "--noproxy",
            "*",
            "--max-time",
            "5",
            "--include",
            "--request",
            method,
        ]);
        if navigate {
            request.args(["--header", "Sec-Fetch-Mode: navigate"]);
        }
        let output = request
            .arg(format!("http://127.0.0.1:8788{path}"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "Wrangler requerido en 127.0.0.1:8788"
        );
        let text = String::from_utf8(output.stdout).unwrap();
        let (headers, body) = text.split_once("\r\n\r\n").unwrap();
        let actual: u16 = headers
            .lines()
            .next()
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(actual, status, "{method} {path}");
        let headers = headers.to_ascii_lowercase();
        if path.starts_with("/v1") {
            assert!(headers.contains("content-type: application/json"));
            assert!(headers.contains("cache-control: no-store"));
            let request_id = headers
                .lines()
                .find_map(|line| line.strip_prefix("x-request-id: "))
                .unwrap();
            let request_id = uuid::Uuid::parse_str(request_id).unwrap();
            if status == 200 {
                let health: HealthResponse = serde_json::from_str(body).unwrap();
                assert_eq!(health.status, "ok");
            } else {
                let error: ApiError = serde_json::from_str(body).unwrap();
                assert_eq!(error.request_id, request_id);
                assert_eq!(
                    error.code,
                    match status {
                        405 => ErrorCode::MethodNotAllowed,
                        503 => ErrorCode::Unavailable,
                        _ => ErrorCode::NotFound,
                    }
                );
            }
            if status == 405 {
                assert!(headers.contains("allow: get"));
            }
        } else {
            assert!(headers.contains("content-type: text/html"));
            assert!(body.contains("lang=\"es-PE\""));
            assert!(body.contains("LiveVentas"));
        }
        println!("OK {method} {path} navigate={navigate}: {status}");
    }
}

#[test]
fn generated_assets_have_correct_mime_types() {
    let dist = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/web/dist");
    let mut seen = std::collections::BTreeSet::new();
    for entry in std::fs::read_dir(dist).expect("Primero ejecutar build-foundation") {
        let path = entry.unwrap().path();
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        let mime = match extension {
            "wasm" => "application/wasm",
            "js" => "text/javascript",
            "css" => "text/css",
            _ => continue,
        };
        let mut asset_url = url::Url::parse("http://127.0.0.1:8788/").unwrap();
        asset_url
            .path_segments_mut()
            .unwrap()
            .push(path.file_name().unwrap().to_str().unwrap());
        let output = Command::new("curl")
            .args([
                "--disable",
                "--silent",
                "--show-error",
                "--noproxy",
                "*",
                "--max-time",
                "5",
                "--output",
                "/dev/null",
                "--write-out",
                "%{http_code}|%{content_type}|%{size_download}",
            ])
            .arg(asset_url.as_str())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "Asset {}: {} ({})",
            path.file_name().unwrap().to_string_lossy(),
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        let result = String::from_utf8(output.stdout).unwrap();
        let fields: Vec<_> = result.split('|').collect();
        assert_eq!(fields[0], "200");
        assert_eq!(fields[1].split(';').next().unwrap(), mime);
        assert!(fields[2].parse::<u64>().unwrap() > 0);
        seen.insert(extension.to_owned());
    }
    assert_eq!(seen.len(), 3, "Deben probarse Wasm, JS generado y CSS");
}
