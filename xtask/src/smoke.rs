//! Smoke HTTP del PoC local. Curl es transporte externo; las aserciones son Rust.
use std::process::Command;

struct Response {
    status: u16,
    content_type: String,
    body: String,
}

fn request(path: &str, navigation: bool) -> Result<Response, String> {
    let url = format!("http://127.0.0.1:8787{path}");
    let mut command = Command::new("curl");
    command.args([
        "--disable",
        "--silent",
        "--show-error",
        "--noproxy",
        "*",
        "--connect-timeout",
        "3",
        "--max-time",
        "5",
        "--include",
    ]);
    if navigation {
        command.args(["--header", "Sec-Fetch-Mode: navigate"]);
    }
    let output = command
        .arg(&url)
        .output()
        .map_err(|error| format!("No se pudo ejecutar curl: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "No se pudo comprobar {url}: {}. Mantén Wrangler abierto en otra terminal.",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let text =
        String::from_utf8(output.stdout).map_err(|_| format!("Respuesta no UTF-8 en {path}"))?;
    let (headers, body) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| format!("Respuesta HTTP incompleta en {path}"))?;
    let status = headers
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| format!("Status HTTP inválido en {path}"))?;
    let content_type = headers
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
        .map(|(_, value)| value.trim().to_ascii_lowercase())
        .ok_or_else(|| format!("Falta Content-Type en {path}"))?;
    Ok(Response {
        status,
        content_type,
        body: body.to_owned(),
    })
}

pub fn run() -> Result<(), String> {
    for (path, navigation, expected_status, mime, expected_body) in [
        (
            "/v1/health",
            false,
            200,
            "application/json",
            r#"{"status":"compile-spike"}"#,
        ),
        ("/v1", true, 404, "application/json", "\"NOT_FOUND\""),
        (
            "/v1/desconocido",
            false,
            404,
            "application/json",
            "\"NOT_FOUND\"",
        ),
        (
            "/v1/desconocido",
            true,
            404,
            "application/json",
            "\"NOT_FOUND\"",
        ),
        ("/", true, 200, "text/html", "<!doctype html>"),
        ("/prueba", true, 200, "text/html", "<!doctype html>"),
    ] {
        let response = request(path, navigation)?;
        if response.status != expected_status {
            return Err(format!(
                "{path}: status {}, esperado {expected_status}",
                response.status
            ));
        }
        if response.content_type.split(';').next() != Some(mime) {
            return Err(format!(
                "{path}: Content-Type {}, esperado {mime}",
                response.content_type
            ));
        }
        let body_matches = if mime == "text/html" {
            response.body.to_ascii_lowercase().contains(expected_body)
        } else if expected_status == 200 {
            response.body.trim() == expected_body
        } else {
            response.body.contains(expected_body)
        };
        if !body_matches {
            return Err(format!(
                "{path}: cuerpo distinto al contrato técnico del PoC"
            ));
        }
        println!(
            "OK {path} navigate={navigation}: {} {}",
            response.status, response.content_type
        );
    }
    println!("6 comprobaciones HTTP del PoC correctas. Auth, DB y RLS no evaluados.");
    Ok(())
}
