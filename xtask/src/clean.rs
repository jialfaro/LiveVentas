//! Reproducibilidad sobre otro stack local nuevo; nunca reset del stack existente.
use super::postgres::execute;
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

struct Stack {
    cli: PathBuf,
    directory: PathBuf,
    project: String,
}
impl Stack {
    fn sql(&self, query: &str) -> Result<String, String> {
        execute(
            "docker",
            &[
                "exec",
                "-i",
                &self.container(),
                "psql",
                "-U",
                "supabase_admin",
                "-d",
                "postgres",
                "-X",
                "-A",
                "-t",
                "-v",
                "ON_ERROR_STOP=1",
            ],
            Some(query),
        )
    }
    fn container(&self) -> String {
        format!("supabase_db_{}", self.project)
    }
    fn cargo(&self, root: &Path, args: &[&str]) -> Result<(), String> {
        println!("cargo {} (stack nuevo aislado)", args.join(" "));
        let status = Command::new("cargo")
            .args(args)
            .current_dir(root)
            .env("LIVEVENTAS_TEST_SUPABASE_WORKDIR", &self.directory)
            .env("LIVEVENTAS_TEST_DB_CONTAINER", self.container())
            .env("LIVEVENTAS_TEST_DB_PORT", "54332")
            .env("LIVEVENTAS_TEST_MAILPIT_URL", "http://127.0.0.1:54334")
            .status()
            .map_err(|_| "Ejecutar suite en stack nuevo")?;
        if !status.success() {
            return Err(
                "Falló suite en stack nuevo; se conserva volumen y se detiene solo ese stack"
                    .into(),
            );
        }
        Ok(())
    }
    fn stop(&self) -> Result<(), String> {
        execute(
            self.cli.to_str().ok_or("Ruta CLI")?,
            &[
                "--workdir",
                self.directory.to_str().ok_or("Ruta workdir")?,
                "stop",
                "--project-id",
                &self.project,
            ],
            None,
        )?;
        Ok(())
    }
}
impl Drop for Stack {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

pub fn verify(root: &Path) -> Result<(), String> {
    for port in [54331, 54332, 54334] {
        drop(
            std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port))
                .map_err(|_| format!("Puerto {port} ocupado; no se tocará el proceso"))?,
        );
    }
    let suffix = execute("openssl", &["rand", "-hex", "4"], None)?;
    let suffix = suffix.trim();
    if suffix.len() != 8 || !suffix.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Identificador de test inválido".into());
    }
    let project = format!("liveventas-clean-{suffix}");
    let directory = root.join(".tools/foundation-clean").join(&project);
    if directory.exists() {
        return Err("Directorio de test ya existe; no se sobrescribe".into());
    }
    fs::create_dir_all(directory.join("supabase/templates")).map_err(|_| "Crear entorno nuevo")?;
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))
        .map_err(|_| "Permisos entorno nuevo")?;
    let config = fs::read_to_string(root.join("supabase/config.jsonc"))
        .map_err(|_| "Leer config")?
        .replace("liveventas-foundation-local", &project)
        .replace("54321", "54331")
        .replace("54322", "54332")
        .replace("54320", "54330")
        .replace("54324", "54334");
    fs::write(directory.join("supabase/config.jsonc"), config).map_err(|_| "Config nueva")?;
    fs::copy(
        root.join("supabase/templates/confirmation.html"),
        directory.join("supabase/templates/confirmation.html"),
    )
    .map_err(|_| "Copiar plantilla declarativa")?;
    fs::create_dir(directory.join("supabase/migrations"))
        .map_err(|_| "Crear directorio de migraciones de prueba")?;
    for migration in [
        "202612160001_foundation.sql",
        "202612160002_tenancy_capacity.sql",
        "202612170001_catalog.sql",
    ] {
        fs::copy(
            root.join("supabase/migrations").join(migration),
            directory.join("supabase/migrations").join(migration),
        )
        .map_err(|_| "Copiar migración inmutable a stack nuevo")?;
    }
    let stack = Stack {
        cli: root.join(".tools/bin/supabase"),
        directory,
        project,
    };
    println!("Stack nuevo {}: puertos 54331/54332/54334, misma red solo loopback. Se conservarán volúmenes al parar.",stack.project);
    execute(
        stack.cli.to_str().ok_or("Ruta CLI")?,
        &[
            "--workdir",
            stack.directory.to_str().ok_or("Ruta workdir")?,
            "config",
            "validate",
        ],
        None,
    )?;
    super::local_stack::start(root, Some(&stack.directory))?;
    for name in [
        format!("supabase_db_{}", stack.project),
        format!("supabase_kong_{}", stack.project),
        format!("supabase_inbucket_{}", stack.project),
    ] {
        let value = execute(
            "docker",
            &[
                "inspect",
                "--format",
                "{{json .NetworkSettings.Ports}}",
                &name,
            ],
            None,
        )?;
        let ports: serde_json::Value =
            serde_json::from_str(&value).map_err(|_| "Puertos Docker inválidos")?;
        for entries in ports
            .as_object()
            .ok_or("Sin puertos Docker")?
            .values()
            .filter_map(|value| value.as_array())
        {
            for binding in entries {
                if binding["HostIp"] != "127.0.0.1" {
                    return Err("Stack nuevo expone un puerto fuera de loopback".into());
                }
            }
        }
    }
    if stack.sql("SELECT count(*) FROM pg_roles WHERE rolname IN ('liveventas_runtime','liveventas_migrator');\n")?.trim()!="0" || stack.sql("SELECT count(*) FROM pg_namespace WHERE nspname='liveventas_private';\n")?.trim()!="0" {return Err("La DB de prueba no está vacía; no se modificará".into());}
    for file in ["server.crt", "server.key"] {
        execute(
            "docker",
            &[
                "cp",
                root.join(".tools/postgres-tls")
                    .join(file)
                    .to_str()
                    .ok_or("Ruta TLS")?,
                &format!(
                    "{}:/var/lib/postgresql/data/liveventas-local-{file}",
                    stack.container()
                ),
            ],
            None,
        )?;
        execute(
            "docker",
            &[
                "exec",
                "--user",
                "root",
                &stack.container(),
                "chown",
                "postgres:postgres",
                &format!("/var/lib/postgresql/data/liveventas-local-{file}"),
            ],
            None,
        )?;
        execute(
            "docker",
            &[
                "exec",
                "--user",
                "root",
                &stack.container(),
                "chmod",
                "600",
                &format!("/var/lib/postgresql/data/liveventas-local-{file}"),
            ],
            None,
        )?;
    }
    stack.sql("ALTER SYSTEM SET ssl_cert_file='/var/lib/postgresql/data/liveventas-local-server.crt'; ALTER SYSTEM SET ssl_key_file='/var/lib/postgresql/data/liveventas-local-server.key'; ALTER SYSTEM SET ssl='on'; SELECT pg_reload_conf();\n")?;
    if stack.sql("SHOW ssl;\n")?.trim() != "on" {
        return Err("TLS no activo en stack nuevo".into());
    }
    for (version, name) in [
        ("202612160001", "202612160001_foundation.sql"),
        ("202612160002", "202612160002_tenancy_capacity.sql"),
        ("202612170001", "202612170001_catalog.sql"),
    ] {
        let ddl = fs::read_to_string(root.join("supabase/migrations").join(name))
            .map_err(|_| "Leer migración")?;
        let digest = Sha256::digest(ddl.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        stack.sql(&format!("BEGIN;\n{ddl}\nINSERT INTO liveventas_private.migration_log VALUES('{version}','{digest}'); COMMIT;\n"))?;
        if version == "202612160001" {
            let fixtures = fs::read_to_string(root.join("spikes/001-postgres/fixtures.sql"))
                .map_err(|_| "Leer fixtures")?;
            stack.sql(&format!("BEGIN;\n{fixtures}\nCOMMIT;\n"))?;
        }
    }
    let password = fs::read_to_string(root.join(".tools/postgres-tls/runtime.password"))
        .map_err(|_| "Credencial runtime local ausente")?;
    let password = password.trim();
    if password.len() != 64 || !password.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Credencial local inválida".into());
    }
    stack.sql(&format!(
        "ALTER ROLE liveventas_runtime LOGIN PASSWORD '{password}';\n"
    ))?;
    stack.cargo(
        root,
        &[
            "test",
            "--locked",
            "-p",
            "liveventas-persistence",
            "--features",
            "native,test-support",
            "--test",
            "rls",
            "--test",
            "onboarding",
            "--test",
            "catalog",
        ],
    )?;
    let result = stack.cargo(root, &["xtask", "test-auth"]);
    // Restaurar configuración dev del stack habitual incluso tras un fallo de E2E.
    let restore = super::auth::prepare(root);
    result?;
    restore?;
    stack.stop()?;
    println!("Arranque DB/Auth vacío + tres migraciones + RLS/onboarding/catalog + HTTPS/Auth/tenancy/E2E/abuso: OK. Stack nuevo detenido, volúmenes conservados; stack habitual intacto.");
    Ok(())
}
