//! Guardas acotadas del repositorio: no sustituyen revisión de seguridad.
use std::{fs, path::Path, process::Command};

fn secret_marker(text: &str) -> bool {
    [
        "sb_secret_",
        "sb_publishable_",
        "ghp_",
        "github_pat_",
        "eyJ",
    ]
    .iter()
    .any(|prefix| {
        text.match_indices(prefix).any(|(offset, _)| {
            text[offset + prefix.len()..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
                .count()
                >= 20
        })
    }) || text.contains(concat!("-----BEGIN ", "PRIVATE KEY-----"))
        || text.contains(concat!("-----BEGIN ", "RSA PRIVATE KEY-----"))
        || text.contains(concat!("-----BEGIN ", "EC PRIVATE KEY-----"))
}

pub fn check(root: &Path) -> Result<(), String> {
    let output = Command::new("git")
        .args([
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "-z",
        ])
        .current_dir(root)
        .output()
        .map_err(|_| "Git no disponible".to_owned())?;
    if !output.status.success() {
        return Err("No se pudo inventariar el repositorio".to_owned());
    }
    let files = String::from_utf8(output.stdout).map_err(|_| "Ruta no UTF-8".to_owned())?;
    for name in files.split('\0').filter(|name| !name.is_empty()) {
        let path = Path::new(name);
        if matches!(
            path.extension().and_then(|s| s.to_str()),
            Some("js" | "ts" | "jsx" | "tsx" | "py" | "php")
        ) {
            return Err(format!("Lenguaje propio no autorizado: {name}"));
        }
        if path.extension().and_then(|s| s.to_str()) == Some("sh")
            && !name.starts_with(".specify/scripts/bash/")
        {
            return Err(format!("Automatización propia debe ser Rust: {name}"));
        }
        let filename = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if (filename.starts_with(".env") || filename.starts_with(".dev.vars"))
            && !filename.ends_with(".example")
        {
            return Err(format!("Archivo de entorno sin ignorar: {name}"));
        }
        let content = fs::read(root.join(path)).map_err(|_| format!("No se pudo leer {name}"))?;
        if let Ok(text) = std::str::from_utf8(&content) {
            if secret_marker(text) {
                // Solo la ruta: nunca el fragmento de credencial.
                return Err(format!("Posible secreto en {name}; revisar sin imprimirlo"));
            }
            if name.starts_with(".github/workflows/") {
                for forbidden in [
                    "wrangler deploy",
                    "cf deploy",
                    "supabase link",
                    "supabase db push",
                    "contents: write",
                ] {
                    if text.contains(forbidden) {
                        return Err(format!("Configuración CI no autorizada en {name}"));
                    }
                }
                for line in text
                    .lines()
                    .filter_map(|line| line.trim().strip_prefix("- uses: "))
                {
                    let pin = line
                        .split('@')
                        .nth(1)
                        .unwrap_or("")
                        .split_whitespace()
                        .next()
                        .unwrap_or("");
                    if pin.len() != 40 || !pin.chars().all(|c| c.is_ascii_hexdigit()) {
                        return Err(format!("Acción CI sin SHA completo en {name}"));
                    }
                }
            }
        }
    }

    let output = Command::new("cargo")
        .args(["metadata", "--locked", "--no-deps", "--format-version", "1"])
        .current_dir(root)
        .output()
        .map_err(|_| "No se pudo ejecutar Cargo metadata".to_owned())?;
    if !output.status.success() {
        return Err("Cargo metadata falló".to_owned());
    }
    let metadata: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|_| "Metadata inválida".to_owned())?;
    for package in metadata["packages"].as_array().ok_or("Sin paquetes")? {
        let name = package["name"].as_str().ok_or("Paquete sin nombre")?;
        let allowed: Option<&[&str]> = match name {
            "liveventas-domain" => Some(&["uuid"]),
            "liveventas-application" => Some(&["liveventas-domain"]),
            "liveventas-contracts" => Some(&["serde", "serde_json", "uuid"]),
            "liveventas-persistence" => Some(&[
                "tokio-postgres",
                "uuid",
                "tokio",
                "rustls",
                "tokio-postgres-rustls",
                "worker",
                "liveventas-postgres-checks",
                "liveventas-domain",
                "liveventas-application",
                "sha2",
            ]),
            "liveventas-api" => Some(&[
                "liveventas-contracts",
                "liveventas-application",
                "liveventas-persistence",
                "worker",
                "uuid",
                "liveventas-domain",
                "serde",
                "serde_json",
                "base64",
                "hmac",
                "sha2",
                "futures-util",
            ]),
            "liveventas-web" => Some(&[
                "liveventas-contracts",
                "liveventas-ui",
                "leptos",
                "leptos_router",
                "web-sys",
                "wasm-bindgen-test",
                "wasm-bindgen-futures",
                "serde",
                "serde_json",
                "uuid",
            ]),
            _ => None,
        };
        if let Some(allowed) = allowed {
            for dependency in package["dependencies"]
                .as_array()
                .ok_or("Sin dependencias")?
            {
                let dependency = dependency["name"]
                    .as_str()
                    .ok_or("Dependencia sin nombre")?;
                if !allowed.contains(&dependency) {
                    return Err(format!("Dependencia fuera de capa: {name} -> {dependency}"));
                }
            }
        }
    }
    println!("Guardas de lenguaje, archivos de entorno, patrones de secretos y capas: OK.");
    println!("El escáner reconoce patrones conocidos; no certifica ausencia de todo secreto.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::secret_marker;

    #[test]
    fn rejects_credentials_without_leaking_them() {
        let synthetic = format!("sb_secret_{}", "x".repeat(30));
        assert!(secret_marker(&synthetic));
        assert!(secret_marker(concat!("-----BEGIN ", "PRIVATE KEY-----")));
        assert!(!secret_marker("sb_secret_ y env(SUPABASE_URL)"));
    }
}
