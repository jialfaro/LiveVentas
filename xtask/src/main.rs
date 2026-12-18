//! Harness de los PoC técnicos; no contiene casos de uso de negocio.
mod auth;
mod clean;
mod foundation;
mod local_stack;
mod postgres;
mod repository;
mod smoke;

use std::{
    env,
    path::PathBuf,
    process::{Command, ExitCode},
};

fn run(program: &str, args: &[&str], directory: &std::path::Path) -> Result<(), String> {
    println!("{} {}", program, args.join(" "));
    let status = Command::new(program)
        .args(args)
        .current_dir(directory)
        .status()
        .map_err(|error| format!("No se pudo ejecutar {program}: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} terminó con {status}"))
    }
}

fn build_worker(root: &std::path::Path) -> Result<(), String> {
    run(
        "worker-build",
        &["--release", ".", "--locked"],
        &root.join("spikes/001-compatibility/worker"),
    )
}

fn execute() -> Result<(), String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("No se encontró la raíz del workspace")?
        .to_path_buf();
    match env::args().nth(1).as_deref() {
        Some("doctor") => {
            for (program, args) in [
                ("rustup", vec!["--version"]),
                ("rustc", vec!["--version"]),
                ("cargo", vec!["--version"]),
                ("rustup", vec!["target", "list", "--installed"]),
                ("trunk", vec!["--version"]),
                ("worker-build", vec!["--version"]),
                ("supabase", vec!["--version"]),
            ] {
                run(program, &args, &root)?;
            }
            run(
                "tooling/wrangler/node_modules/.bin/wrangler",
                &["--version"],
                &root,
            )
        }
        Some("check-spikes") => {
            run("cargo", &["fmt", "--all", "--", "--check"], &root)?;
            run("cargo", &["check", "--locked", "-p", "xtask"], &root)?;
            for (package, feature) in [
                ("liveventas-spike-web", "browser"),
                ("liveventas-spike-worker", "worker"),
            ] {
                run(
                    "cargo",
                    &[
                        "check",
                        "--locked",
                        "-p",
                        package,
                        "--target",
                        "wasm32-unknown-unknown",
                        "--features",
                        feature,
                    ],
                    &root,
                )?;
                run(
                    "cargo",
                    &[
                        "clippy",
                        "--locked",
                        "-p",
                        package,
                        "--target",
                        "wasm32-unknown-unknown",
                        "--features",
                        feature,
                        "--",
                        "-D",
                        "warnings",
                    ],
                    &root,
                )?;
            }
            Ok(())
        }
        Some("build-worker") => build_worker(&root),
        Some("test-http") => foundation::test_http(&root),
        Some("prepare-auth") => auth::prepare(&root),
        Some("build-auth") => auth::build(&root),
        Some("test-auth") => {
            let mode = match env::args().nth(2).as_deref() {
                Some("--demo") => auth::TestMode::Demo,
                Some("--review") => auth::TestMode::Review,
                None => auth::TestMode::All,
                _ => return Err("Uso: cargo xtask test-auth".into()),
            };
            auth::test(&root, mode)
        }
        Some("demo-local") => {
            let review = match env::args().nth(2).as_deref() {
                Some("--review") => true,
                None => false,
                _ => return Err("Uso: cargo xtask demo-local [--review]".into()),
            };
            clean::demo(&root, review)
        }
        Some("verify-clean-foundation") => clean::verify(&root),
        Some("prepare-postgres") => postgres::prepare(&root),
        Some("test-postgres-probe") => postgres::test(&root),
        Some("migrate-foundation") => postgres::migrate(&root),
        Some("operator-access") => postgres::operator_access(&root, env::args().nth(2), env::args().nth(3), env::args().nth(4)),
        Some("test-rls-worker") => postgres::test_rls(&root),
        Some("test-data-api") => postgres::test_data_api(&root),
        Some("test-db-constraints") => postgres::test_constraints(),
        Some("build-postgres-probe") => run("worker-build", &["--release", ".", "--locked"], &root.join("spikes/001-postgres/worker")),
        Some("build-api") => run(
            "worker-build",
            &["--release", ".", "--locked", "--features", "worker"],
            &root.join("apps/api"),
        ),
        Some("build-foundation") => {
            run("trunk", &["build", "--release"], &root.join("apps/web"))?;
            run("worker-build", &["--release", ".", "--locked", "--features", "worker"], &root.join("apps/api"))
        }
        Some("smoke-http") => smoke::run(),
        Some("check-local-stack") => local_stack::check(&root),
        Some("start-local-stack") => local_stack::start(&root,None),
        Some("check-repository") => repository::check(&root),
        Some("build-spikes") => {
            run(
                "trunk",
                &["build", "--release"],
                &root.join("spikes/001-compatibility/web"),
            )?;
            build_worker(&root)
        }
        _ => Err(
            "Uso: cargo xtask doctor|check-spikes|build-worker|build-spikes|smoke-http|start-local-stack|check-local-stack|check-repository|build-api|build-foundation|test-http|prepare-postgres|build-postgres-probe|test-postgres-probe|migrate-foundation|test-rls-worker|test-data-api|test-db-constraints|prepare-auth|build-auth|test-auth|verify-clean-foundation|demo-local [--review]".to_owned(),
        ),
    }
}

fn main() -> ExitCode {
    match execute() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
