#![cfg(all(feature = "native", not(target_arch = "wasm32")))]
use std::path::Path;

#[tokio::test(flavor = "current_thread")]
async fn native_tls_rls_and_transaction_isolation() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let password = std::fs::read_to_string(root.join(".tools/postgres-tls/runtime.password"))
        .expect("Preparar entorno local primero");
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
        .user("liveventas_runtime")
        .password(&password);
    let mut client = liveventas_persistence::connect_native(config, &ca)
        .await
        .expect("TLS nativo requerido");
    let mut wrong = tokio_postgres::Config::new();
    wrong
        .host("wrong-host.invalid")
        .hostaddr(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST))
        .port(
            std::env::var("LIVEVENTAS_TEST_DB_PORT")
                .unwrap_or_else(|_| "54322".into())
                .parse()
                .unwrap(),
        )
        .dbname("postgres")
        .user("liveventas_runtime")
        .password(&password);
    assert!(
        liveventas_persistence::connect_native(wrong, &ca)
            .await
            .is_err(),
        "Hostname TLS incorrecto debe rechazarse"
    );
    let tx = liveventas_persistence::begin_identity(
        &mut client,
        uuid::Uuid::parse_str("10000000-0000-4000-8000-000000000001").unwrap(),
    )
    .await
    .unwrap();
    tx.rollback().await.unwrap();
    liveventas_postgres_checks::run(&mut client)
        .await
        .expect("RLS y transacciones requeridas");
}
