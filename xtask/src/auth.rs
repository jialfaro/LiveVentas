//! Configuración y suites BFF exclusivamente locales; credenciales fuera de Git.
use super::postgres::execute;
use std::{fs, os::unix::fs::PermissionsExt, path::Path};

pub(crate) fn status(root: &Path) -> Result<serde_json::Value, String> {
    let mut args = Vec::new();
    let workdir = std::env::var("LIVEVENTAS_TEST_SUPABASE_WORKDIR").ok();
    if let Some(ref workdir) = workdir {
        args.extend(["--workdir", workdir.as_str()]);
    }
    args.extend(["status", "--output", "json"]);
    let value = execute(
        root.join(".tools/bin/supabase")
            .to_str()
            .ok_or("Ruta CLI")?,
        &args,
        None,
    )?;
    serde_json::from_str(&value).map_err(|_| "Status Supabase inválido".into())
}

pub fn prepare(root: &Path) -> Result<(), String> {
    super::local_stack::check(root)?;
    let dir = root.join(".tools/foundation-auth");
    fs::create_dir_all(&dir).map_err(|_| "Directorio Auth local")?;
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))
        .map_err(|_| "Permisos Auth local")?;
    let secret_file = dir.join("csrf.secret");
    if !secret_file.exists() {
        fs::write(
            &secret_file,
            execute("openssl", &["rand", "-hex", "32"], None)?,
        )
        .map_err(|_| "Secreto CSRF local")?;
        fs::set_permissions(&secret_file, fs::Permissions::from_mode(0o600))
            .map_err(|_| "Permisos secreto local")?;
    }
    let secret = fs::read_to_string(secret_file).map_err(|_| "Leer CSRF local")?;
    let password = super::postgres::app_password(root, "runtime.password")?;
    let operator_password = super::postgres::app_password(root, "operator.password")?;
    let secret = secret.trim();
    if secret.len() != 64 || !secret.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Credencial local inválida; no se imprime".into());
    }
    for file in ["ca.crt", "server.crt", "server.key"] {
        if !root.join(".tools/postgres-tls").join(file).is_file() {
            return Err("Ejecutar prepare-postgres primero".into());
        }
    }
    let status = status(root)?;
    let key = status["PUBLISHABLE_KEY"]
        .as_str()
        .filter(|v| v.starts_with("sb_publishable_"))
        .ok_or("Clave publicable local ausente")?;
    let port = std::env::var("LIVEVENTAS_TEST_DB_PORT").unwrap_or_else(|_| "54322".into());
    if !["54322", "54332"].contains(&port.as_str()) {
        return Err("Puerto DB local de prueba inválido".into());
    }
    let vars = format!(
        "CSRF_SECRET=\"{secret}\"\nSUPABASE_PUBLISHABLE_KEY=\"{key}\"\n\
         DATABASE_URL=\"postgresql://liveventas_runtime:{password}@127.0.0.1:{port}/postgres?sslmode=require\"\n\
         OPERATOR_DATABASE_URL=\"postgresql://liveventas_operator:{operator_password}@127.0.0.1:{port}/postgres?sslmode=require\"\n"
    );
    let vars_file = dir.join(".dev.vars");
    // Permisos antes de escribir cualquier credencial.
    let file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&vars_file)
        .map_err(|_| "Archivo Auth local")?;
    file.set_permissions(fs::Permissions::from_mode(0o600))
        .map_err(|_| "Permisos dev vars")?;
    use std::io::Write;
    {
        let mut file = file;
        file.write_all(vars.as_bytes())
            .map_err(|_| "Escritura dev vars")?;
    }
    let path = |value: &Path| {
        serde_json::to_string(value.to_str().ok_or("Ruta no UTF-8")?)
            .map_err(|_| "Ruta local".to_owned())
    };
    let config = include_str!("../../tooling/foundation-auth.template.toml")
        .replace("@API_PATH@", &path(&root.join("apps/api/build/index.js"))?)
        .replace("@ASSETS_PATH@", &path(&root.join("apps/web/dist"))?);
    let config = if port == "54332" {
        config.replace(
            "http://127.0.0.1:54321",
            &format!("http://127.0.0.1:{}", super::clean::API_PORT),
        )
    } else {
        config
    };
    fs::write(dir.join("wrangler.toml"), config).map_err(|_| "Config Auth local")?;
    println!("Entorno Auth preparado en .tools/foundation-auth (ignorado, credenciales 600). Sin cambios de trust global.");
    Ok(())
}

pub fn build(root: &Path) -> Result<(), String> {
    super::run("trunk", &["build", "--release"], &root.join("apps/web"))?;
    super::run(
        "worker-build",
        &[
            "--release",
            ".",
            "--locked",
            "--features",
            "worker,local-development",
        ],
        &root.join("apps/api"),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TestMode {
    All,
    Demo,
    Review,
}

fn wait_for_review(access: &Path) -> Result<(), String> {
    if !access.is_file() {
        return Err("La revisión no preparó el archivo de acceso".into());
    }
    println!("Revisión lista. Acceso sintético: {}", access.display());
    println!("Pulsa Intro para cerrar esta sesión. Caduca en 60 minutos.");
    let (finished, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = std::io::stdin().read_line(&mut String::new());
        let _ = finished.send(result);
    });
    let _ = wait.recv_timeout(std::time::Duration::from_secs(3600));
    Ok(())
}

pub fn test(root: &Path, mode: TestMode) -> Result<(), String> {
    let isolated = std::env::var("LIVEVENTAS_TEST_DB_CONTAINER").is_ok_and(|value| {
        value
            .strip_prefix("supabase_db_liveventas-clean-")
            .is_some_and(|suffix| {
                suffix.len() == 8 && suffix.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
    });
    if mode != TestMode::All && !isolated {
        return Err("Ejecutar la demo con cargo xtask demo-local".into());
    }
    prepare(root)?;
    build(root)?;
    let cert = root.join(".tools/postgres-tls/server.crt");
    let tls_key = root.join(".tools/postgres-tls/server.key");
    let nonce = execute("openssl", &["rand", "-hex", "8"], None)?;
    let nonce = nonce.trim();
    if nonce.len() != 16 || !nonce.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Identificador de estado local inválido".into());
    }
    let state = root
        .join(".tools/foundation-auth")
        .join(format!("test-{nonce}"));
    fs::create_dir(&state).map_err(|_| "Crear estado aislado para pruebas Auth")?;
    let start_worker = |suite: &str| {
        let suite_state = state.join(suite);
        super::foundation::start_worker_with_args(
            root,
            ".tools/foundation-auth/wrangler.toml",
            "127.0.0.1:8788",
            &[(
                "NODE_EXTRA_CA_CERTS",
                root.join(".tools/postgres-tls/ca.crt")
                    .to_str()
                    .ok_or("Ruta CA")?
                    .into(),
            )],
            &[
                "--https-cert-path",
                cert.to_str().ok_or("Ruta cert")?,
                "--https-key-path",
                tls_key.to_str().ok_or("Ruta key")?,
                "--persist-to",
                suite_state.to_str().ok_or("Ruta de estado local")?,
            ],
        )
    };
    let config = status(root)?;
    let jwt_secret = config["JWT_SECRET"]
        .as_str()
        .ok_or("Secreto JWT local de pruebas ausente")?;
    let operator_suite = |suite: &str, tests: &[&str]| {
        let _worker = start_worker(suite)?;
        let key = config["PUBLISHABLE_KEY"]
            .as_str()
            .ok_or("Clave publicable local de pruebas ausente")?;
        let url = config["API_URL"]
            .as_str()
            .ok_or("URL Auth local de pruebas ausente")?;
        let access = state.join("acceso-demo.txt");
        let mut vars = vec![
            ("LIVEVENTAS_TEST_AUTH_KEY", key),
            ("LIVEVENTAS_TEST_AUTH_URL", url),
        ];
        if mode == TestMode::Review {
            vars.push((
                "LIVEVENTAS_DEMO_REVIEW_ACCESS",
                access.to_str().ok_or("Ruta de revisión inválida")?,
            ));
        }
        let result = {
            let _driver = start_driver(root)?;
            test_https_with_env(root, jwt_secret, tests, &vars)
        };
        if mode == TestMode::Review {
            let result = result.and_then(|()| wait_for_review(&access));
            if access.is_file() {
                fs::remove_file(access).map_err(|_| "No se pudo retirar el acceso sintético")?;
            }
            result
        } else {
            result
        }
    };
    if mode != TestMode::All {
        return operator_suite("demo", &["demo_e2e"]);
    }
    {
        let _worker = start_worker("foundation")?;
        let _driver = start_driver(root)?;
        test_https(
            root,
            jwt_secret,
            &["auth", "tenancy", "catalog", "catalog_e2e", "e2e", "live"],
        )?;
    }
    operator_suite("operator", &["operator", "operator_e2e"])?;
    // Wrangler conserva los contadores en disco entre arranques. Cada grupo
    // usa un directorio propio y aplica el mismo límite a la IP loopback.
    {
        let _worker = start_worker("sales")?;
        let _driver = start_driver(root)?;
        test_https(root, jwt_secret, &["sales", "sales_e2e"])?;
        super::run(
            "cargo",
            &[
                "test",
                "--locked",
                "-p",
                "liveventas-foundation-tests",
                "--test",
                "abuse",
            ],
            root,
        )?;
    }
    if isolated {
        let _worker = start_worker("pilot")?;
        test_https(root, jwt_secret, &["pilot"])?;
    }
    Ok(())
}

fn test_https(root: &Path, jwt_secret: &str, tests: &[&str]) -> Result<(), String> {
    test_https_with_env(root, jwt_secret, tests, &[])
}

fn test_https_with_env(
    root: &Path,
    jwt_secret: &str,
    tests: &[&str],
    vars: &[(&str, &str)],
) -> Result<(), String> {
    let mut args = vec!["test", "--locked", "-p", "liveventas-foundation-tests"];
    args.extend(tests.iter().flat_map(|&test| ["--test", test]));
    args.extend(["--", "--nocapture"]);
    println!("cargo {} (solo local)", args.join(" "));
    let result = std::process::Command::new("cargo")
        .args(args)
        .env("LIVEVENTAS_TEST_JWT_SECRET", jwt_secret)
        .envs(vars.iter().copied())
        .current_dir(root)
        .status()
        .map_err(|_| "Ejecutar suite HTTPS local")?;
    if result.success() {
        Ok(())
    } else {
        Err(format!("Falló suite HTTPS local: {}", tests.join(", ")))
    }
}

struct Driver(std::process::Child);
impl Drop for Driver {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn start_driver(root: &Path) -> Result<Driver, String> {
    drop(
        std::net::TcpListener::bind("127.0.0.1:9515")
            .map_err(|_| "9515 ocupado; no se tocará ese proceso")?,
    );
    let binary = std::env::var_os("CHROMEDRIVER")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.join(".tools/webdriver/chromedriver-mac-arm64/chromedriver"));
    let child = std::process::Command::new(binary)
        .args(["--port=9515", "--allowed-ips=127.0.0.1"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|_| "ChromeDriver compatible requerido")?;
    let mut driver = Driver(child);
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_secs(10) {
        if driver
            .0
            .try_wait()
            .map_err(|_| "Estado ChromeDriver")?
            .is_some()
        {
            return Err("ChromeDriver terminó".into());
        }
        if std::net::TcpStream::connect("127.0.0.1:9515").is_ok() {
            return Ok(driver);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err("Timeout ChromeDriver".into())
}
