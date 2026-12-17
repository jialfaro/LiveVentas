//! Integración HTTP real con un Worker local temporal; sin cloud ni DB.
use std::{
    net::{TcpListener, TcpStream},
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub(crate) struct LocalWorker(Child);

impl Drop for LocalWorker {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(Some(_))) {
            return;
        }
        // SIGINT permite que Wrangler cierre también sus procesos workerd.
        let _ = Command::new("kill")
            .args(["-INT", &self.0.id().to_string()])
            .status();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(3) {
            if matches!(self.0.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub(crate) fn start_worker(
    root: &Path,
    config: &str,
    address: &str,
    extra_env: &[(&str, String)],
) -> Result<LocalWorker, String> {
    start_worker_with_args(root, config, address, extra_env, &[])
}

pub(crate) fn start_worker_with_args(
    root: &Path,
    config: &str,
    address: &str,
    extra_env: &[(&str, String)],
    extra_args: &[&str],
) -> Result<LocalWorker, String> {
    // No ejecutar suites contra un proceso anterior o ajeno.
    drop(
        TcpListener::bind(address)
            .map_err(|_| format!("Puerto {address} ocupado; no se tocará ese proceso"))?,
    );
    let child = Command::new(root.join("tooling/wrangler/node_modules/.bin/wrangler"))
        .args(["dev", "--local", "--config", config])
        .args(extra_args)
        .env("WRANGLER_SEND_METRICS", "false")
        .env("WRANGLER_WRITE_LOGS", "false")
        .env_remove("NODE_EXTRA_CA_CERTS")
        .envs(extra_env.iter().map(|(key, value)| (*key, value)))
        .env(
            "WRANGLER_LOG_PATH",
            root.join(".tools/logs/foundation-http.log"),
        )
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "No se pudo iniciar Wrangler local".to_owned())?;
    let mut worker = LocalWorker(child);
    let start = Instant::now();
    loop {
        if worker
            .0
            .try_wait()
            .map_err(|_| "No se pudo consultar Wrangler")?
            .is_some()
        {
            return Err("Wrangler terminó antes de aceptar conexiones".into());
        }
        if TcpStream::connect(address).is_ok() {
            break;
        }
        if start.elapsed() > Duration::from_secs(60) {
            return Err("Timeout de Wrangler local".into());
        }
        thread::sleep(Duration::from_millis(250));
    }
    Ok(worker)
}

pub fn test_http(root: &Path) -> Result<(), String> {
    let _worker = start_worker(root, "apps/api/wrangler.toml", "127.0.0.1:8788", &[])?;
    super::run(
        "cargo",
        &[
            "test",
            "--locked",
            "-p",
            "liveventas-foundation-tests",
            "--test",
            "http",
            "--",
            "--nocapture",
        ],
        root,
    )
}
