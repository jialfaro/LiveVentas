use liveventas_application::onboard;
use liveventas_persistence::tenancy::PgTenancy;
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
use tokio_postgres::Client;
use uuid::Uuid;

pub fn user(suffix: u8) -> Uuid {
    Uuid::parse_str(&format!("10000000-0000-4000-8000-{suffix:012}")).unwrap()
}
pub async fn connect() -> Client {
    connect_role("liveventas_runtime", "runtime.password").await
}
pub async fn connect_role(role: &str, password_file: &str) -> Client {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let password = std::fs::read_to_string(root.join(".tools/postgres-tls").join(password_file))
        .expect("Migrar primero");
    let ca = std::fs::read(root.join(".tools/postgres-tls/ca.crt")).unwrap();
    let mut config = tokio_postgres::Config::new();
    config
        .host("127.0.0.1")
        .port(
            std::env::var("LIVEVENTAS_TEST_DB_PORT")
                .unwrap_or_else(|_| "54322".into())
                .parse()
                .unwrap(),
        )
        .dbname("postgres")
        .user(role)
        .password(password);
    liveventas_persistence::connect_native(config, &ca)
        .await
        .expect("TLS local requerido")
}
pub fn admin(query: &str) -> String {
    let container = std::env::var("LIVEVENTAS_TEST_DB_CONTAINER")
        .unwrap_or_else(|_| "supabase_db_liveventas-foundation-local".into());
    assert!(
        container == "supabase_db_liveventas-foundation-local"
            || container
                .strip_prefix("supabase_db_liveventas-clean-")
                .is_some_and(|s| s.len() == 8 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    );
    let mut child = Command::new("docker")
        .args([
            "exec",
            "-i",
            &container,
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
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(query.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "Inspección de fixtures falló; salida privada omitida"
    );
    String::from_utf8(output.stdout).unwrap()
}
pub async fn tenant() -> Uuid {
    let mut c = connect().await;
    let id = Uuid::new_v4();
    onboard(
        &mut PgTenancy::new(&mut c),
        user(1),
        id,
        "Fixture catálogo",
        Uuid::new_v4(),
        Uuid::new_v4(),
    )
    .await
    .unwrap();
    assert_eq!(admin(&format!("SELECT count(*) FROM liveventas_private.tenants t JOIN auth.users u ON u.id=t.created_by WHERE t.id='{id}' AND u.raw_app_meta_data->>'liveventas_fixture'='true';")).trim(),"1");
    admin(&format!(
        "INSERT INTO liveventas_private.memberships VALUES('{id}','{}','OWNER','INACTIVE');",
        user(4)
    ));
    id
}
pub fn seller(tenant: Uuid) {
    // Solo tienda recién creada por tenant(); mantener plan/capacidad coherentes.
    assert_eq!(admin(&format!("SELECT count(*) FROM liveventas_private.tenants t JOIN auth.users u ON u.id=t.created_by WHERE t.id='{tenant}' AND u.raw_app_meta_data->>'liveventas_fixture'='true';")).trim(),"1");
    admin(&format!("BEGIN; UPDATE liveventas_private.subscriptions SET plan_code='PRO' WHERE tenant_id='{tenant}'; INSERT INTO liveventas_private.memberships VALUES('{tenant}','{}','SELLER','ACTIVE'); UPDATE liveventas_private.member_capacity SET active_members=2 WHERE tenant_id='{tenant}'; COMMIT;",user(3)));
}
pub fn code(error: tokio_postgres::Error, expected: &str) {
    assert_eq!(
        error.code().map(|c| c.code()),
        Some(expected),
        "SQLSTATE inesperado; detalle omitido"
    );
}
