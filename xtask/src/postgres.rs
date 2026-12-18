//! Preparación TLS y rol sintético de un spike exclusivamente local.
use std::{
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Stdio},
};

pub const CONTAINER: &str = "supabase_db_liveventas-foundation-local";
pub(crate) const MIGRATIONS: &[(&str, &str)] = &[
    ("202612160001", "202612160001_foundation.sql"),
    ("202612160002", "202612160002_tenancy_capacity.sql"),
    ("202612170001", "202612170001_catalog.sql"),
    ("202612170002", "202612170002_live_sessions.sql"),
    ("202612170003", "202612170003_checkout.sql"),
    ("202612170004", "202612170004_order_operations.sql"),
    ("202612180001", "202612180001_reservation_holds.sql"),
    ("202612180002", "202612180002_reservation_settlement.sql"),
    ("202612180003", "202612180003_reservation_settings.sql"),
    ("202612180004", "202612180004_variant_price_changes.sql"),
    ("202612180005", "202612180005_subscription_periods.sql"),
    ("202612180006", "202612180006_order_quota_calendar.sql"),
    ("202612180007", "202612180007_operator.sql"),
    ("202612180008", "202612180008_operator_mfa.sql"),
];

pub(crate) fn execute(program: &str, args: &[&str], input: Option<&str>) -> Result<String, String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| format!("No se pudo ejecutar {program}"))?;
    if let Some(input) = input {
        child
            .stdin
            .take()
            .ok_or("Sin stdin")?
            .write_all(input.as_bytes())
            .map_err(|_| "Fallo stdin")?;
    }
    let output = child
        .wait_with_output()
        .map_err(|_| "Fallo esperando herramienta")?;
    if !output.status.success() {
        return Err(format!(
            "Falló {program} {} ({}); stderr omitido para no filtrar secretos",
            args.join(" "),
            output.status
        ));
    }
    String::from_utf8(output.stdout).map_err(|_| "Salida no UTF-8".into())
}

fn sql(query: &str) -> Result<String, String> {
    execute(
        "docker",
        &[
            "exec",
            "-i",
            CONTAINER,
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

pub(crate) const APP_ROLES: &[(&str, &str)] = &[
    ("liveventas_runtime", "runtime.password"),
    ("liveventas_operator", "operator.password"),
];

pub(crate) fn app_password(root: &Path, file: &str) -> Result<String, String> {
    let value = fs::read_to_string(root.join(".tools/postgres-tls").join(file))
        .map_err(|_| "Ejecutar migrate-foundation primero")?;
    if !valid_password(&value) {
        return Err("Credencial local inválida; no se imprime".into());
    }
    Ok(value)
}

fn valid_password(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn local_uuid(input: Option<String>) -> Result<String, String> {
    let value = input.ok_or("Falta UUID")?.to_ascii_lowercase();
    if value.len() != 36
        || !value.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
    {
        return Err("UUID inválido".into());
    }
    Ok(value)
}

pub fn operator_access(
    root: &Path,
    action: Option<String>,
    user: Option<String>,
    factor: Option<String>,
) -> Result<(), String> {
    let (status, factor) = match action.as_deref() {
        Some("grant") => ("ACTIVE", local_uuid(factor)?),
        Some("revoke") => ("INACTIVE", String::new()),
        _ => {
            return Err(
                "Uso: cargo xtask operator-access grant UUID FACTOR_UUID | revoke UUID".into(),
            )
        }
    };
    let user = local_uuid(user)?;
    super::local_stack::check(root)?;
    let access = include_str!("../sql/operator_access.sql");
    let count = sql(&format!(
        "BEGIN;\n\\set operator_user {user}\n\\set operator_status {status}\n\\set operator_factor '{factor}'\n{access}\nCOMMIT;\n"
    ))?;
    if count.lines().any(|line| line == "1") {
        println!("Acceso de operador local actualizado y auditado.");
    } else {
        println!(
            "Cero cambios. Revisa la cuenta sintética, su estado y el factor TOTP verificado."
        );
    }
    Ok(())
}

pub fn prepare(root: &Path) -> Result<(), String> {
    super::local_stack::check(root)?;
    let tls = root.join(".tools/postgres-tls");
    fs::create_dir_all(&tls).map_err(|_| "No se pudo crear directorio TLS")?;
    fs::set_permissions(&tls, fs::Permissions::from_mode(0o700)).map_err(|_| "Permisos TLS")?;
    let ca = tls.join("ca.crt");
    let ca_key = tls.join("ca.key");
    let server = tls.join("server.crt");
    let server_key = tls.join("server.key");
    let csr = tls.join("server.csr");
    let ext = tls.join("server.ext");
    let path = |p: &std::path::PathBuf| p.to_str().ok_or("Ruta TLS no UTF-8").map(str::to_owned);
    if !ca.exists() {
        execute(
            "openssl",
            &[
                "req",
                "-x509",
                "-newkey",
                "rsa:2048",
                "-sha256",
                "-noenc",
                "-days",
                "30",
                "-keyout",
                &path(&ca_key)?,
                "-out",
                &path(&ca)?,
                "-subj",
                "/CN=LiveVentas local development CA",
                "-addext",
                "basicConstraints=critical,CA:TRUE",
                "-addext",
                "keyUsage=critical,keyCertSign,cRLSign",
            ],
            None,
        )?;
    }
    if !server.exists() {
        execute(
            "openssl",
            &[
                "req",
                "-new",
                "-newkey",
                "rsa:2048",
                "-sha256",
                "-noenc",
                "-keyout",
                &path(&server_key)?,
                "-out",
                &path(&csr)?,
                "-subj",
                "/CN=localhost",
            ],
            None,
        )?;
        fs::write(&ext, "basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\nsubjectAltName=DNS:localhost,IP:127.0.0.1\n").map_err(|_| "Escritura ext TLS")?;
        execute(
            "openssl",
            &[
                "x509",
                "-req",
                "-in",
                &path(&csr)?,
                "-CA",
                &path(&ca)?,
                "-CAkey",
                &path(&ca_key)?,
                "-CAcreateserial",
                "-out",
                &path(&server)?,
                "-days",
                "30",
                "-sha256",
                "-extfile",
                &path(&ext)?,
            ],
            None,
        )?;
    }
    for key in [&ca_key, &server_key] {
        fs::set_permissions(key, fs::Permissions::from_mode(0o600))
            .map_err(|_| "Permisos clave TLS")?;
    }
    execute(
        "openssl",
        &[
            "verify",
            "-CAfile",
            &path(&ca)?,
            "-verify_ip",
            "127.0.0.1",
            &path(&server)?,
        ],
        None,
    )?;
    for (source, destination) in [
        (&server, "liveventas-local-server.crt"),
        (&server_key, "liveventas-local-server.key"),
    ] {
        execute(
            "docker",
            &[
                "cp",
                &path(source)?,
                &format!("{CONTAINER}:/var/lib/postgresql/data/{destination}"),
            ],
            None,
        )?;
    }
    execute(
        "docker",
        &[
            "exec",
            "--user",
            "root",
            CONTAINER,
            "chown",
            "postgres:postgres",
            "/var/lib/postgresql/data/liveventas-local-server.crt",
            "/var/lib/postgresql/data/liveventas-local-server.key",
        ],
        None,
    )?;
    execute(
        "docker",
        &[
            "exec",
            "--user",
            "root",
            CONTAINER,
            "chmod",
            "600",
            "/var/lib/postgresql/data/liveventas-local-server.key",
        ],
        None,
    )?;
    sql(
        "ALTER SYSTEM SET ssl_cert_file='/var/lib/postgresql/data/liveventas-local-server.crt';\n",
    )?;
    sql("ALTER SYSTEM SET ssl_key_file='/var/lib/postgresql/data/liveventas-local-server.key';\n")?;
    sql("ALTER SYSTEM SET ssl=on;\n")?;
    sql("SELECT pg_reload_conf();\n")?;
    if sql("SHOW ssl;\n")?.trim() != "on" {
        return Err("PostgreSQL no activó TLS".into());
    }

    let password_file = tls.join("probe.password");
    let role_exists =
        sql("SELECT count(*) FROM pg_roles WHERE rolname='liveventas_probe_001';\n")?.trim() == "1";
    if !role_exists {
        let password = execute("openssl", &["rand", "-hex", "32"], None)?;
        let password = password.trim();
        if password.len() != 64 || !password.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("Generador de clave inválido".into());
        }
        // Únicamente DDL de rol de prueba; valor generado y validado, jamás del cliente.
        sql(&format!("CREATE ROLE liveventas_probe_001 LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION NOBYPASSRLS PASSWORD '{password}';\n"))?;
        fs::write(&password_file, password).map_err(|_| "No se pudo guardar clave local")?;
        fs::set_permissions(&password_file, fs::Permissions::from_mode(0o600))
            .map_err(|_| "Permisos clave local")?;
    } else if !password_file.exists() {
        return Err("Rol de prueba ya existe sin credencial local; no se alterará".into());
    }
    if sql("SELECT count(*) FROM pg_roles r WHERE r.rolname='liveventas_probe_001' AND (r.rolsuper OR r.rolbypassrls OR r.rolcreatedb OR r.rolcreaterole OR r.rolreplication OR EXISTS(SELECT 1 FROM pg_auth_members WHERE member=r.oid));\n")?.trim() != "0" { return Err("Rol de prueba tiene privilegios inesperados".into()); }
    println!("TLS local activado; certificado verificado para 127.0.0.1. Rol sintético restringido preparado.");
    println!("CA y claves solo en .tools/postgres-tls; no se modificó el llavero del Mac.");
    Ok(())
}

pub fn test(root: &Path) -> Result<(), String> {
    super::run(
        "worker-build",
        &["--release", ".", "--locked"],
        &root.join("spikes/001-postgres/worker"),
    )?;
    let password = fs::read_to_string(root.join(".tools/postgres-tls/probe.password"))
        .map_err(|_| "Primero ejecutar prepare-postgres")?;
    if password.len() != 64 || !password.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("Credencial de prueba local inválida".into());
    }
    let connection = format!(
        "postgresql://liveventas_probe_001:{password}@127.0.0.1:54322/postgres?sslmode=verify-full"
    );
    for (trust_ca, route) in [
        (false, "direct"),
        (true, "direct"),
        (false, "binding"),
        (true, "binding"),
    ] {
        let mut environment = vec![(
            "CLOUDFLARE_HYPERDRIVE_LOCAL_CONNECTION_STRING_HYPERDRIVE",
            connection.clone(),
        )];
        if trust_ca {
            environment.push((
                "NODE_EXTRA_CA_CERTS",
                root.join(".tools/postgres-tls/ca.crt")
                    .to_str()
                    .ok_or("Ruta CA inválida")?
                    .to_owned(),
            ));
        }
        let _worker = super::foundation::start_worker(
            root,
            "spikes/001-postgres/worker/wrangler.toml",
            "127.0.0.1:8790",
            &environment,
        )?;
        let output = execute(
            "curl",
            &[
                "--disable",
                "--silent",
                "--show-error",
                "--noproxy",
                "*",
                "--max-time",
                "30",
                "--request",
                "POST",
                "--write-out",
                "\n%{http_code}",
                if route == "direct" {
                    "http://127.0.0.1:8790/probe/direct"
                } else {
                    "http://127.0.0.1:8790/probe"
                },
            ],
            None,
        )?;
        let (body, status) = output
            .rsplit_once('\n')
            .ok_or("Respuesta HTTP incompleta")?;
        let value: serde_json::Value =
            serde_json::from_str(body).map_err(|_| "Respuesta probe no JSON")?;
        if !trust_ca {
            if status != "502" || value["code"] != "TLS_CONNECT_FAILED" {
                return Err("La conexión sin CA no fue rechazada como se esperaba".into());
            }
            println!("OK {route}: conexión rechazada sin CA de desarrollo.");
        } else {
            if status != "200" {
                return Err(format!(
                    "Spike falló en etapa {}",
                    value["code"].as_str().unwrap_or("desconocida")
                ));
            }
            for flag in [
                "tls",
                "restricted_role",
                "parameterized",
                "commit",
                "rollback",
                "context_reuse",
            ] {
                if value[flag] != true {
                    return Err(format!("Comprobación de probe fallida: {flag}"));
                }
            }
            println!("OK Worker Rust ({route}): TLS validado, rol restringido, parámetros, commit/rollback y contexto reutilizado.");
        }
    }
    println!("Esto no prueba RLS de tablas operativas, Auth ni el pool Hyperdrive remoto.");
    Ok(())
}

pub fn migrate(root: &Path) -> Result<(), String> {
    super::local_stack::check(root)?;
    if sql("SHOW ssl;\n")?.trim() != "on" {
        return Err("Primero preparar y probar TLS".into());
    }
    let file = root.join("supabase/migrations/202612160001_foundation.sql");
    let hash = execute(
        "openssl",
        &[
            "dgst",
            "-sha256",
            file.to_str().ok_or("Ruta migración inválida")?,
        ],
        None,
    )?;
    let hash = hash.split_whitespace().last().ok_or("Sin hash migración")?;
    if hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("Hash inválido".into());
    }
    let exists =
        !sql("SELECT coalesce(to_regclass('liveventas_private.migration_log')::text,'');\n")?
            .trim()
            .is_empty();
    if exists {
        let previous = sql(
            "SELECT sha256 FROM liveventas_private.migration_log WHERE version='202612160001';\n",
        )?;
        if previous.trim() != hash {
            return Err("Migración aplicada cambió o falta ledger; no se sobrescribirá".into());
        }
    } else {
        if sql("SELECT (SELECT count(*) FROM pg_namespace WHERE nspname='liveventas_private')+(SELECT count(*) FROM pg_roles WHERE rolname IN ('liveventas_runtime','liveventas_migrator'));\n")?.trim() != "0" { return Err("Esquema/roles ya existen sin ledger; detener para revisar".into()); }
        let ddl = fs::read_to_string(file).map_err(|_| "No se pudo leer migración")?;
        sql(&format!("BEGIN;\n{ddl}\nINSERT INTO liveventas_private.migration_log VALUES ('202612160001','{hash}');\nCOMMIT;\n"))?;
    }
    let collision = sql("SELECT count(*) FROM auth.users WHERE id IN ('10000000-0000-4000-8000-000000000001','10000000-0000-4000-8000-000000000002','10000000-0000-4000-8000-000000000003','10000000-0000-4000-8000-000000000004') AND coalesce(raw_app_meta_data->>'liveventas_fixture','false')<>'true';\n")?;
    if collision.trim() != "0" {
        return Err("IDs de fixtures ya ocupados por usuarios no marcados como sintéticos".into());
    }
    let fixtures = fs::read_to_string(root.join("spikes/001-postgres/fixtures.sql"))
        .map_err(|_| "No se pudo leer fixtures")?;
    sql(&format!("BEGIN;\n{fixtures}\nCOMMIT;\n"))?;
    for &(version, name) in &MIGRATIONS[1..] {
        let path = root.join("supabase/migrations").join(name);
        let ddl = fs::read_to_string(&path).map_err(|_| format!("Leer migración {version}"))?;
        use sha2::{Digest, Sha256};
        let digest: String = Sha256::digest(ddl.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let existing = sql(&format!(
            "SELECT sha256 FROM liveventas_private.migration_log WHERE version='{version}';\n"
        ))?;
        if existing.trim().is_empty() {
            sql(&format!("BEGIN;\n{ddl}\nINSERT INTO liveventas_private.migration_log VALUES('{version}','{digest}');\nCOMMIT;\n"))?;
        } else if existing.trim() != digest {
            return Err(format!(
                "Migración {version} aplicada difiere; no se sobrescribe"
            ));
        }
    }
    for &(role, file) in APP_ROLES {
        let path = root.join(".tools/postgres-tls").join(file);
        if !path.exists() {
            let password = execute("openssl", &["rand", "-hex", "32"], None)?;
            let password = password.trim();
            if !valid_password(password) {
                return Err("Clave local inválida".into());
            }
            sql(&format!("ALTER ROLE {role} LOGIN PASSWORD '{password}';\n"))?;
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .map_err(|_| "Abrir archivo de clave local")?;
            file.set_permissions(fs::Permissions::from_mode(0o600))
                .map_err(|_| "Permisos clave local")?;
            file.write_all(password.as_bytes())
                .map_err(|_| "Escritura clave local")?;
        }
    }
    println!(
        "{} migraciones verificadas por SHA256; fixtures sintéticas locales preparadas.",
        MIGRATIONS.len()
    );
    Ok(())
}

pub fn test_rls(root: &Path) -> Result<(), String> {
    super::run(
        "worker-build",
        &["--release", ".", "--locked"],
        &root.join("spikes/001-postgres/worker"),
    )?;
    let password = fs::read_to_string(root.join(".tools/postgres-tls/runtime.password"))
        .map_err(|_| "Primero migrar entorno local")?;
    if password.len() != 64 || !password.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("Clave local inválida".into());
    }
    let environment=vec![
        ("CLOUDFLARE_HYPERDRIVE_LOCAL_CONNECTION_STRING_HYPERDRIVE",format!("postgresql://liveventas_runtime:{password}@127.0.0.1:54322/postgres?sslmode=verify-full")),
        ("NODE_EXTRA_CA_CERTS",root.join(".tools/postgres-tls/ca.crt").to_str().ok_or("Ruta CA inválida")?.to_owned()),
    ];
    let _worker = super::foundation::start_worker(
        root,
        "spikes/001-postgres/worker/wrangler.toml",
        "127.0.0.1:8790",
        &environment,
    )?;
    let output = execute(
        "curl",
        &[
            "--disable",
            "--silent",
            "--show-error",
            "--noproxy",
            "*",
            "--max-time",
            "30",
            "--request",
            "POST",
            "--write-out",
            "\n%{http_code}",
            "http://127.0.0.1:8790/probe/rls",
        ],
        None,
    )?;
    let (body, status) = output
        .rsplit_once('\n')
        .ok_or("Respuesta Worker incompleta")?;
    let value: serde_json::Value = serde_json::from_str(body).map_err(|_| "Worker sin JSON")?;
    if status != "200" || value["rls"] != true {
        return Err(format!(
            "RLS Worker falló: {}",
            value["stage"].as_str().unwrap_or("desconocido")
        ));
    }
    if sql("SELECT count(*) FROM liveventas_private.tenants WHERE slug LIKE 'rollback-probe-%';\n")?
        .trim()
        != "0"
    {
        return Err("Rollback dejó tenants persistidos".into());
    }
    println!("OK RLS Worker: aislamiento A/B, OWNER/SELLER/inactivo, grants, bootstrap rollback y conexión reutilizada.");
    Ok(())
}

pub fn test_data_api(root: &Path) -> Result<(), String> {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    use hmac::{Hmac, KeyInit, Mac};
    use sha2::Sha256;
    let status = execute(
        root.join(".tools/bin/supabase")
            .to_str()
            .ok_or("Ruta CLI inválida")?,
        &["status", "--output", "json"],
        None,
    )?;
    let config: serde_json::Value =
        serde_json::from_str(&status).map_err(|_| "Status CLI no JSON")?;
    let key = config["PUBLISHABLE_KEY"]
        .as_str()
        .or_else(|| config["ANON_KEY"].as_str())
        .ok_or("Status sin clave publicable/anon")?;
    let secret = config["JWT_SECRET"]
        .as_str()
        .ok_or("Status sin secreto local de firma de fixtures")?;
    if !key
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return Err("Clave local con formato inesperado".into());
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| "Reloj inválido")?
        .as_secs();
    for user in [
        "10000000-0000-4000-8000-000000000001",
        "10000000-0000-4000-8000-000000000002",
    ] {
        let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
        let claims=URL_SAFE_NO_PAD.encode(serde_json::to_vec(&serde_json::json!({"sub":user,"role":"authenticated","aud":"authenticated","iss":"http://127.0.0.1:54321/auth/v1","iat":now,"exp":now+120})).map_err(|_|"Claims inválidos")?);
        let signed = format!("{header}.{claims}");
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes())
            .map_err(|_| "Clave fixture inválida")?;
        mac.update(signed.as_bytes());
        let token = format!(
            "{signed}.{}",
            URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
        );
        for (path, profile, expected) in [
            ("/auth/v1/user", "", 200),
            ("/rest/v1/tenants?select=id", "liveventas_private", 406),
            (
                "/rest/v1/memberships?select=tenant_id",
                "liveventas_private",
                406,
            ),
            ("/rest/v1/tenants?select=id", "public", 404),
            ("/rest/v1/memberships?select=tenant_id", "public", 404),
            ("/rest/v1/plans?select=code", "liveventas_private", 406),
            (
                "/rest/v1/subscriptions?select=tenant_id",
                "liveventas_private",
                406,
            ),
            ("/rest/v1/audit_events?select=id", "liveventas_private", 406),
            (
                "/rest/v1/onboarding_requests?select=key",
                "liveventas_private",
                406,
            ),
            ("/rest/v1/plans?select=code", "public", 404),
            ("/rest/v1/subscriptions?select=tenant_id", "public", 404),
            ("/rest/v1/audit_events?select=id", "public", 404),
            ("/rest/v1/onboarding_requests?select=key", "public", 404),
            (
                "/rest/v1/member_capacity?select=tenant_id",
                "liveventas_private",
                406,
            ),
            (
                "/rest/v1/membership_requests?select=key",
                "liveventas_private",
                406,
            ),
            ("/rest/v1/member_capacity?select=tenant_id", "public", 404),
            ("/rest/v1/membership_requests?select=key", "public", 404),
            ("/rest/v1/products?select=id", "liveventas_private", 406),
            ("/rest/v1/variants?select=id", "liveventas_private", 406),
            (
                "/rest/v1/inventory?select=variant_id",
                "liveventas_private",
                406,
            ),
            (
                "/rest/v1/stock_movements?select=id",
                "liveventas_private",
                406,
            ),
            ("/rest/v1/customers?select=id", "liveventas_private", 406),
            (
                "/rest/v1/catalog_requests?select=key",
                "liveventas_private",
                406,
            ),
            ("/rest/v1/products?select=id", "public", 404),
            ("/rest/v1/variants?select=id", "public", 404),
            ("/rest/v1/inventory?select=variant_id", "public", 404),
            ("/rest/v1/stock_movements?select=id", "public", 404),
            ("/rest/v1/customers?select=id", "public", 404),
            ("/rest/v1/catalog_requests?select=key", "public", 404),
            (
                "/rest/v1/live_sessions?select=id",
                "liveventas_private",
                406,
            ),
            (
                "/rest/v1/live_requests?select=key",
                "liveventas_private",
                406,
            ),
            ("/rest/v1/live_sessions?select=id", "public", 404),
            ("/rest/v1/live_requests?select=key", "public", 404),
            ("/rest/v1/orders?select=id", "liveventas_private", 406),
            (
                "/rest/v1/order_items?select=order_id",
                "liveventas_private",
                406,
            ),
            (
                "/rest/v1/order_usage?select=tenant_id",
                "liveventas_private",
                406,
            ),
            (
                "/rest/v1/sale_requests?select=key",
                "liveventas_private",
                406,
            ),
            ("/rest/v1/orders?select=id", "public", 404),
            ("/rest/v1/order_items?select=order_id", "public", 404),
            ("/rest/v1/order_usage?select=tenant_id", "public", 404),
            ("/rest/v1/sale_requests?select=key", "public", 404),
            (
                "/rest/v1/payment_entries?select=id",
                "liveventas_private",
                406,
            ),
            (
                "/rest/v1/order_status_history?select=id",
                "liveventas_private",
                406,
            ),
            (
                "/rest/v1/order_operation_requests?select=key",
                "liveventas_private",
                406,
            ),
            ("/rest/v1/payment_entries?select=id", "public", 404),
            ("/rest/v1/order_status_history?select=id", "public", 404),
            (
                "/rest/v1/order_operation_requests?select=key",
                "public",
                404,
            ),
            (
                "/rest/v1/reservation_status_history?select=id",
                "liveventas_private",
                406,
            ),
            (
                "/rest/v1/reservation_status_history?select=id",
                "public",
                404,
            ),
            (
                "/rest/v1/reservation_settings_requests?select=key",
                "liveventas_private",
                406,
            ),
            (
                "/rest/v1/reservation_settings_requests?select=key",
                "public",
                404,
            ),
            (
                "/rest/v1/variant_price_changes?select=key",
                "liveventas_private",
                406,
            ),
            ("/rest/v1/variant_price_changes?select=key", "public", 404),
            (
                "/rest/v1/subscription_periods?select=tenant_id",
                "liveventas_private",
                406,
            ),
            (
                "/rest/v1/subscription_periods?select=tenant_id",
                "public",
                404,
            ),
            (
                "/rest/v1/effective_subscriptions?select=tenant_id",
                "liveventas_private",
                406,
            ),
            (
                "/rest/v1/effective_subscriptions?select=tenant_id",
                "public",
                404,
            ),
            (
                "/rest/v1/operator_memberships?select=user_id",
                "liveventas_private",
                406,
            ),
            (
                "/rest/v1/operator_memberships?select=user_id",
                "public",
                404,
            ),
            (
                "/rest/v1/operator_membership_events?select=id",
                "liveventas_private",
                406,
            ),
            (
                "/rest/v1/operator_membership_events?select=id",
                "public",
                404,
            ),
            (
                "/rest/v1/operator_subscription_activations?select=tenant_id",
                "liveventas_private",
                406,
            ),
            (
                "/rest/v1/operator_subscription_activations?select=tenant_id",
                "public",
                404,
            ),
        ] {
            // Headers por stdin: tokens y claves no aparecen en argv ni logs.
            let input=format!("url = \"http://127.0.0.1:54321{path}\"\nheader = \"apikey: {key}\"\nheader = \"Authorization: Bearer {token}\"\nheader = \"Accept-Profile: {profile}\"\n");
            let output = execute(
                "curl",
                &[
                    "--disable",
                    "--silent",
                    "--show-error",
                    "--noproxy",
                    "*",
                    "--max-time",
                    "5",
                    "--config",
                    "-",
                    "--write-out",
                    "\n%{http_code}",
                ],
                Some(&input),
            )?;
            let (body, status) = output.rsplit_once('\n').ok_or("Data API incompleta")?;
            if status.parse::<u16>().ok() != Some(expected) {
                let failure: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                let code = failure["error_code"]
                    .as_str()
                    .or_else(|| failure["code"].as_str())
                    .unwrap_or("sin_codigo");
                let code: String = code
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                return Err(format!(
                    "Data API fixture: status {status}, esperado {expected}, código {code}"
                ));
            }
            let response: serde_json::Value =
                serde_json::from_str(body).map_err(|_| "Data API no JSON")?;
            if expected == 200 && response["id"] != user {
                return Err("JWT fixture no identifica usuario esperado".into());
            }
            if expected == 406 && response["code"] != "PGRST106" {
                return Err("Schema privado no fue rechazado como no expuesto".into());
            }
        }
    }
    for bearer in [None, Some("invalid-fixture-token")] {
        let authorization = bearer
            .map(|value| format!("header = \"Authorization: Bearer {value}\"\n"))
            .unwrap_or_default();
        let input=format!("url = \"http://127.0.0.1:54321/rest/v1/tenants?select=id\"\nheader = \"apikey: {key}\"\nheader = \"Accept-Profile: liveventas_private\"\n{authorization}");
        let output = execute(
            "curl",
            &[
                "--disable",
                "--silent",
                "--show-error",
                "--noproxy",
                "*",
                "--max-time",
                "5",
                "--config",
                "-",
                "--write-out",
                "\n%{http_code}",
            ],
            Some(&input),
        )?;
        let (_, status) = output.rsplit_once('\n').ok_or("Data API sin estado")?;
        if !["401", "403"].contains(&status) && !(bearer.is_none() && status == "406") {
            return Err(format!(
                "Acceso sin sesión/token falso no fue denegado: {status}"
            ));
        }
    }
    println!("OK Data API: JWT A/B válidos en Auth; 30 tablas y una vista privadas, ausentes de public, sin sesión/token falso denegados.");
    println!("No se ejecutó login/BFF ni se almacenaron/imprimieron tokens o claves.");
    Ok(())
}

pub fn test_constraints() -> Result<(), String> {
    for (query,expected) in [
        ("INSERT INTO liveventas_private.audit_events(id,tenant_id,actor_id,event_type,request_id) VALUES(gen_random_uuid(),'20000000-0000-4000-8000-000000000002','10000000-0000-4000-8000-000000000001','fixture.constraint',gen_random_uuid())","23503"),
        ("WITH k AS (SELECT gen_random_uuid() AS id) INSERT INTO liveventas_private.onboarding_requests(user_id,operation,key,request_hash,tenant_id) SELECT '10000000-0000-4000-8000-000000000001'::uuid,'CREATE_TENANT',id,'fixture','20000000-0000-4000-8000-000000000001'::uuid FROM k UNION ALL SELECT '10000000-0000-4000-8000-000000000001'::uuid,'CREATE_TENANT',id,'fixture','20000000-0000-4000-8000-000000000001'::uuid FROM k","23505"),
        ("INSERT INTO liveventas_private.plans VALUES('INVALID_FIXTURE',-1,1,1,1)","23514"),
    ] {
        let mut child=Command::new("docker").args(["exec","-i",CONTAINER,"psql","-U","supabase_admin","-d","postgres","-X","-v","ON_ERROR_STOP=1","-v","VERBOSITY=sqlstate"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|_|"No se pudo iniciar psql de constraints")?;
        child.stdin.take().ok_or("Sin stdin")?.write_all(format!("BEGIN;\n{query};\nROLLBACK;\n").as_bytes()).map_err(|_|"Escritura constraints")?;
        let result=child.wait_with_output().map_err(|_|"Espera constraints")?;
        if result.status.success() || !String::from_utf8_lossy(&result.stderr).split_whitespace().any(|value|value==expected) {return Err(format!("Constraint no produjo SQLSTATE {expected}"));}
    }
    println!("OK constraints: FK compuesta cross-tenant (23503), idempotencia única (23505) y monto no negativo (23514). Todas las transacciones revertidas.");
    Ok(())
}
