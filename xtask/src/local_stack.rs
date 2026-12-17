//! Diagnóstico local de solo lectura. No consulta claves ni contenido de negocio.
use std::{path::Path, process::Command};

// Solo categorías conocidas: nunca devuelve stderr ni fragmentos de credenciales.
fn start_diagnostic(stderr: &str) -> String {
    let lower = stderr.to_ascii_lowercase();
    let mut categories = Vec::new();
    for (needle, label) in [
        ("42501", "SQLSTATE 42501: permisos insuficientes"),
        ("42P01", "SQLSTATE 42P01: tabla inexistente"),
        ("42710", "SQLSTATE 42710: objeto duplicado"),
        ("42P07", "SQLSTATE 42P07: tabla duplicada"),
        ("3F000", "SQLSTATE 3F000: esquema inexistente"),
        ("migration", "migraciones durante el arranque"),
        ("permission denied", "permiso denegado"),
        ("must be owner", "se requiere propietario"),
        ("already exists", "objeto ya existente"),
        ("unhealthy", "servicio no saludable"),
        ("health check", "comprobación de salud"),
        ("toomanyrequests", "límite de descargas de imágenes"),
        ("pull access denied", "descarga de imagen denegada"),
        ("manifest unknown", "imagen o tag inexistente"),
        ("no space left", "disco insuficiente"),
        ("connection refused", "conexión rechazada"),
        ("address already in use", "puerto ocupado"),
        ("port is already allocated", "puerto ya asignado"),
        ("timed out", "timeout"),
    ] {
        if lower.contains(&needle.to_ascii_lowercase()) {
            categories.push(label);
        }
    }
    if categories.is_empty() {
        "causa no clasificada; salida privada omitida".into()
    } else {
        categories.join("; ")
    }
}

pub fn start(root: &Path, workdir: Option<&Path>) -> Result<(), String> {
    let mut command = Command::new(root.join(".tools/bin/supabase"));
    if let Some(workdir) = workdir {
        command.arg("--workdir").arg(workdir);
    }
    let output = command
        .args(["start", "--network-id", "liveventas-foundation-loopback"])
        .current_dir(root)
        .output()
        .map_err(|_| "No se pudo iniciar Supabase local")?;
    if !output.status.success() {
        return Err(format!(
            "Supabase local no inició ({}): {}",
            output.status,
            start_diagnostic(&format!(
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
            ))
        ));
    }
    println!("Supabase local iniciado; variables y claves omitidas.");
    Ok(())
}

fn docker(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("docker")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|_| "No se pudo ejecutar Docker".to_owned())?;
    if !output.status.success() {
        return Err("Consulta Docker fallida: comprueba daemon, permisos y stack local".to_owned());
    }
    String::from_utf8(output.stdout).map_err(|_| "Salida Docker no UTF-8".to_owned())
}

fn verify_binding(bindings: &str, port: &str) -> Result<(), String> {
    let expected = format!("127.0.0.1:{port}");
    let actual: Vec<_> = bindings.lines().filter(|line| !line.is_empty()).collect();
    if actual != [expected.as_str()] {
        return Err(format!(
            "Binding inesperado para {port}: se requiere solo {expected}"
        ));
    }
    Ok(())
}

pub fn check(root: &Path) -> Result<(), String> {
    for (container, port) in [
        ("supabase_db_liveventas-foundation-local", "54322"),
        ("supabase_kong_liveventas-foundation-local", "54321"),
        ("supabase_inbucket_liveventas-foundation-local", "54324"),
    ] {
        let bindings = docker(
            root,
            &[
                "inspect",
                "--format",
                "{{range .NetworkSettings.Ports}}{{range .}}{{.HostIp}}:{{.HostPort}}{{println}}{{end}}{{end}}",
                container,
            ],
        )?;
        verify_binding(&bindings, port)?;
        let health = docker(
            root,
            &[
                "inspect",
                "--format",
                "{{.State.Running}}|{{if .State.Health}}{{.State.Health.Status}}{{end}}",
                container,
            ],
        )?;
        if health.trim() != "true|healthy" {
            return Err(format!("{container}: aún no está running/healthy"));
        }
        println!("OK {container}: healthy, solo 127.0.0.1:{port}");
    }
    docker(
        root,
        &[
            "exec",
            "supabase_db_liveventas-foundation-local",
            "pg_isready",
            "-h",
            "127.0.0.1",
            "-p",
            "5432",
        ],
    )?;
    println!("PostgreSQL acepta conexiones. Auth funcional, RLS y TLS no evaluados.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{start_diagnostic, verify_binding};

    #[test]
    fn start_failure_reports_categories_without_credentials() {
        let secret = format!("sb_secret_{}", "x".repeat(32));
        let output = start_diagnostic(&format!(
            "migration failed: must be owner of table users (SQLSTATE 42501); token={secret}"
        ));
        assert!(output.contains("42501") && output.contains("migraciones"));
        assert!(!output.contains(&secret) && !output.contains("users"));
        assert_eq!(
            start_diagnostic(&secret),
            "causa no clasificada; salida privada omitida"
        );
    }

    #[test]
    fn rejects_public_or_missing_bindings() {
        for value in [
            "0.0.0.0:54322\n",
            "[::]:54322\n",
            "127.0.0.1:54322\n[::]:54322\n",
            "",
            "127.0.0.1:54321\n",
        ] {
            assert!(verify_binding(value, "54322").is_err());
        }
    }

    #[test]
    fn accepts_only_expected_loopback_port() {
        assert!(verify_binding("127.0.0.1:54322\n", "54322").is_ok());
    }
}
