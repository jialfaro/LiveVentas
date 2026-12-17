//! Diagnóstico local de solo lectura. No consulta claves ni contenido de negocio.
use std::{path::Path, process::Command};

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
    use super::verify_binding;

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
