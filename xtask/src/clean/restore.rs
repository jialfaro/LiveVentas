//! Respaldo lógico del stack sintético y restauración en otra base del mismo clúster local.
use super::{execute, Stack};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
    time::Instant,
};

const TARGET: &str = "liveventas_restore";
const SNAPSHOT: &str = r#"
SELECT format(
    'SELECT %L || ''|'' || count(*) || ''|'' ||
        md5(coalesce(string_agg(digest,'''' ORDER BY digest COLLATE "C"),'''')) FROM
        (SELECT md5(to_jsonb(source_row)::text) AS digest FROM %I.%I AS source_row) AS rows;',
    schemaname || '.' || tablename, schemaname, tablename)
FROM pg_tables
WHERE schemaname='liveventas_private'
   OR (schemaname='auth' AND tablename IN ('users','identities','mfa_factors'))
ORDER BY schemaname,tablename
\gexec
"#;

const ACCESS_CHECK: &str = r#"
\set QUIET on
BEGIN READ ONLY;
SET LOCAL ROLE liveventas_runtime;
SELECT set_config('liveventas.user_id','10000000-0000-4000-8000-000000000001',true) AS ignored
\gset
SELECT 'runtime-a|' || (
    EXISTS (SELECT 1 FROM liveventas_private.tenants WHERE id='20000000-0000-4000-8000-000000000001')
    AND NOT EXISTS (SELECT 1 FROM liveventas_private.tenants WHERE id='20000000-0000-4000-8000-000000000002')
    AND NOT has_table_privilege(current_user,'liveventas_private.operator_memberships','SELECT')
);
SELECT set_config('liveventas.user_id','10000000-0000-4000-8000-000000000002',true) AS ignored
\gset
SELECT 'runtime-b|' || (
    EXISTS (SELECT 1 FROM liveventas_private.tenants WHERE id='20000000-0000-4000-8000-000000000002')
    AND NOT EXISTS (SELECT 1 FROM liveventas_private.tenants WHERE id='20000000-0000-4000-8000-000000000001')
);
ROLLBACK;
BEGIN READ ONLY;
SET LOCAL ROLE liveventas_operator;
SELECT 'operator|' || (
    NOT EXISTS (SELECT id FROM liveventas_private.tenants)
    AND NOT has_table_privilege(current_user,'liveventas_private.customers','SELECT')
    AND NOT has_table_privilege(current_user,'liveventas_private.payment_entries','SELECT')
);
ROLLBACK;
"#;

fn require_success(output: Output, program: &str) -> Result<Vec<u8>, String> {
    if output.status.success() {
        return Ok(output.stdout);
    }
    let details = String::from_utf8_lossy(&output.stderr);
    let category = [
        "permission denied",
        "already exists",
        "does not exist",
        "not available",
        "violates",
    ]
    .into_iter()
    .find(|pattern| details.contains(pattern))
    .unwrap_or("detalle privado omitido");
    Err(format!("{program} falló ({}, {category})", output.status))
}

pub(super) fn verify(stack: &Stack) -> Result<(), String> {
    let users = stack.sql(
        "SELECT count(*) FROM auth.users WHERE NOT (
             coalesce(raw_app_meta_data->>'liveventas_fixture','false')='true'
             OR coalesce(email,'') ~ '^foundation-[0-9a-f]{32}@example[.]test$'
         );",
    )?;
    if users.trim() != "0" {
        return Err("El simulacro requiere exclusivamente cuentas sintéticas".into());
    }
    let container = stack.container();
    let snapshot = stack.sql(SNAPSHOT)?;
    let before = Instant::now();
    let archive = require_success(
        Command::new("docker")
            .args([
                "exec",
                &container,
                "pg_dump",
                "--username=supabase_admin",
                "--format=custom",
                "--no-password",
                "postgres",
            ])
            .output()
            .map_err(|_| "No se pudo ejecutar pg_dump local")?,
        "pg_dump",
    )?;
    let backup_ms = before.elapsed().as_millis();

    let recovery = Instant::now();
    execute(
        "docker",
        &[
            "exec",
            &container,
            "createdb",
            "--username=supabase_admin",
            "--template=template0",
            TARGET,
        ],
        None,
    )?;
    let mut restore = Command::new("docker")
        .args([
            "exec",
            "-i",
            &container,
            "pg_restore",
            "--username=supabase_admin",
            "--no-password",
            "--dbname=liveventas_restore",
            "--single-transaction",
            "--exit-on-error",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "No se pudo iniciar pg_restore local")?;
    let written = restore
        .stdin
        .take()
        .ok_or("Sin stdin de pg_restore")?
        .write_all(&archive);
    let output = restore
        .wait_with_output()
        .map_err(|_| "Fallo esperando pg_restore local")?;
    require_success(output, "pg_restore")?;
    written.map_err(|_| "Fallo de transporte del respaldo sintético")?;
    if stack.query(TARGET, SNAPSHOT)? != snapshot {
        return Err("El contenido restaurado difiere del origen".into());
    }
    let grants = stack.query(TARGET, ACCESS_CHECK)?;
    if grants.lines().collect::<Vec<_>>() != ["runtime-a|true", "runtime-b|true", "operator|true"] {
        return Err("No se verificó el aislamiento RLS y los grants en la base restaurada".into());
    }

    let tables = snapshot.lines().count();
    for table in [
        "liveventas_private.orders",
        "liveventas_private.payment_entries",
        "liveventas_private.operator_subscription_activations",
        "auth.users",
        "auth.mfa_factors",
    ] {
        let count = snapshot
            .lines()
            .find_map(|line| {
                let (name, rest) = line.split_once('|')?;
                (name == table)
                    .then(|| rest.split('|').next()?.parse::<u64>().ok())
                    .flatten()
            })
            .filter(|count| *count > 0)
            .ok_or_else(|| format!("El respaldo de prueba carece de filas en {table}"))?;
        println!("Restaurado {table}: {count} filas.");
    }
    let hash: String = Sha256::digest(&archive)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    println!(
        "Respaldo lógico: {} bytes, SHA-256 {hash}, copia {backup_ms} ms. Recuperación local verificada: {} ms, {tables} tablas, RLS A/B y grants de operador.",
        archive.len(), recovery.elapsed().as_millis()
    );
    Ok(())
}
