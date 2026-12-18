//! Reproducibilidad sobre otro stack local nuevo; nunca reset del stack existente.
mod restore;

use super::postgres::{execute, MIGRATIONS};
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

pub(crate) const API_PORT: u16 = 54341;

struct Stack {
    cli: PathBuf,
    directory: PathBuf,
    project: String,
}
impl Stack {
    fn sql(&self, query: &str) -> Result<String, String> {
        self.query("postgres", query)
    }

    fn query(&self, database: &str, query: &str) -> Result<String, String> {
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
                database,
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
    fn auth(&self, root: &Path, args: &[&str]) -> Result<(), String> {
        let result = self.cargo(root, args);
        // Recuperar la configuración habitual también al fallar la prueba.
        let restore = super::auth::prepare(root);
        result?;
        restore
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

fn start(root: &Path) -> Result<Stack, String> {
    for port in [API_PORT, 54332, 54334] {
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
        .replace("54321", &API_PORT.to_string())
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
    for &(_, migration) in MIGRATIONS {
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
    println!("Stack nuevo {}: puertos {API_PORT}/54332/54334, misma red solo loopback. Se conservarán volúmenes al parar.",stack.project);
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
    for &(version, name) in MIGRATIONS {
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
    for &(role, file) in super::postgres::APP_ROLES {
        let password = super::postgres::app_password(root, file)?;
        stack.sql(&format!("ALTER ROLE {role} LOGIN PASSWORD '{password}';\n"))?;
    }
    Ok(stack)
}

pub fn demo(root: &Path, review: bool) -> Result<(), String> {
    let stack = start(root)?;
    let mode = if review { "--review" } else { "--demo" };
    stack.auth(root, &["xtask", "test-auth", mode])?;
    stack.stop()?;
    if review {
        println!("Sesión de revisión cerrada. Volúmenes del stack sintético conservados.");
    } else {
        println!("Demo local verificada. Capturas y CSV sintético en test-results/demo-local.");
    }
    Ok(())
}

pub fn verify(root: &Path) -> Result<(), String> {
    let stack = start(root)?;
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
            "--test",
            "live",
            "--test",
            "sales",
            "--test",
            "operator",
        ],
    )?;
    stack.auth(root, &["xtask", "test-auth"])?;
    restore::verify(&stack)?;
    stack.stop()?;
    println!("Arranque DB/Auth vacío + migraciones + RLS + HTTPS/Auth/E2E + carga y restauración: OK. Stack nuevo detenido y volúmenes conservados.");
    Ok(())
}
