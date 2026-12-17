use liveventas_application::{onboard, AddSeller, StoreError, TenancyStore};
use liveventas_persistence::{begin_identity, tenancy::PgTenancy};
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
use uuid::Uuid;

async fn connect() -> tokio_postgres::Client {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let password = std::fs::read_to_string(root.join(".tools/postgres-tls/runtime.password"))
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
        .user("liveventas_runtime")
        .password(password);
    liveventas_persistence::connect_native(config, &ca)
        .await
        .expect("TLS real requerido")
}
fn admin(sql: &str) -> String {
    let container = std::env::var("LIVEVENTAS_TEST_DB_CONTAINER")
        .unwrap_or_else(|_| "supabase_db_liveventas-foundation-local".into());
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
        .write_all(sql.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "Preparación/inspección de fixtures locales falló; no se imprime SQL privado"
    );
    String::from_utf8(output.stdout).unwrap()
}
fn fixture(suffix: u8) -> Uuid {
    Uuid::parse_str(&format!("10000000-0000-4000-8000-{suffix:012}")).unwrap()
}

#[tokio::test(flavor = "current_thread")]
async fn bootstrap_failure_rolls_back_every_row_and_connection_context() {
    let mut client = connect().await;
    let id = Uuid::new_v4();
    let key = Uuid::new_v4();
    let result = onboard(
        &mut PgTenancy::new(&mut client).fail_after_membership(),
        fixture(1),
        id,
        "Rollback real",
        key,
        Uuid::new_v4(),
    )
    .await;
    assert!(matches!(result, Err(StoreError::Unavailable)));
    let context: Option<String> = client
        .query_one(
            "SELECT nullif(current_setting('liveventas.user_id',true),'')",
            &[],
        )
        .await
        .unwrap()
        .get(0);
    assert!(context.is_none());
    for table in [
        "tenants",
        "memberships",
        "subscriptions",
        "audit_events",
        "onboarding_requests",
        "member_capacity",
    ] {
        let column = if table == "tenants" {
            "id"
        } else {
            "tenant_id"
        };
        assert_eq!(
            admin(&format!(
                "SELECT count(*) FROM liveventas_private.{table} WHERE {column}='{id}';\n"
            ))
            .trim(),
            "0"
        );
    }
    let tenant = onboard(
        &mut PgTenancy::new(&mut client),
        fixture(1),
        id,
        "Rollback real",
        key,
        Uuid::new_v4(),
    )
    .await
    .unwrap();
    assert_eq!(tenant.id, id);
    let repeat = onboard(
        &mut PgTenancy::new(&mut client),
        fixture(1),
        Uuid::new_v4(),
        "  Rollback real ",
        key,
        Uuid::new_v4(),
    )
    .await
    .unwrap();
    assert_eq!(repeat.id, id);
    assert_eq!(
        admin(&format!(
            "SELECT count(*) FROM liveventas_private.audit_events WHERE tenant_id='{id}';\n"
        ))
        .trim(),
        "1"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn last_member_slot_is_serialized_and_roles_are_rechecked() {
    let id = Uuid::new_v4();
    let owner = fixture(1);
    // Solo setup sintético, no mutación privilegiada del API. Cada ejecución tiene tenant nuevo.
    admin(&format!("BEGIN; INSERT INTO liveventas_private.plans VALUES('TEST_TWO_MEMBERS',0,20,30,2) ON CONFLICT DO NOTHING; INSERT INTO liveventas_private.tenants(id,name,slug,created_by) VALUES('{id}','Fixture cupo','fixture-{id}','{owner}'); INSERT INTO liveventas_private.memberships VALUES('{id}','{owner}','OWNER','ACTIVE'); INSERT INTO liveventas_private.subscriptions(tenant_id,plan_code,status) VALUES('{id}','TEST_TWO_MEMBERS','ACTIVE'); INSERT INTO liveventas_private.member_capacity VALUES('{id}',1); COMMIT;\n"));
    let mut first = connect().await;
    let mut second = connect().await;
    let key_a = Uuid::new_v4();
    let key_b = Uuid::new_v4();
    let a = AddSeller {
        user: owner,
        tenant: id,
        target: fixture(2),
        key: key_a,
        request_id: Uuid::new_v4(),
    };
    let b = AddSeller {
        user: owner,
        tenant: id,
        target: fixture(4),
        key: key_b,
        request_id: Uuid::new_v4(),
    };
    let mut store_a = PgTenancy::new(&mut first);
    let mut store_b = PgTenancy::new(&mut second);
    let (a, b) = tokio::join!(store_a.add_seller(a), store_b.add_seller(b));
    assert_eq!([a.is_ok(), b.is_ok()].into_iter().filter(|v| *v).count(), 1);
    let (winner, key) = match (a, b) {
        (Ok(a), Err(StoreError::Capacity)) => (a, key_a),
        (Err(StoreError::Capacity), Ok(b)) => (b, key_b),
        _ => panic!("El último cupo no se serializó correctamente"),
    };
    assert_eq!(admin(&format!("SELECT active_members FROM liveventas_private.member_capacity WHERE tenant_id='{id}';\n")).trim(),"2");
    assert_eq!(admin(&format!("SELECT count(*) FROM liveventas_private.memberships WHERE tenant_id='{id}' AND status='ACTIVE';\n")).trim(),"2");
    let mut client = connect().await;
    let mut store = PgTenancy::new(&mut client);
    assert!(store
        .add_seller(AddSeller {
            user: owner,
            tenant: id,
            target: winner.user_id,
            key,
            request_id: Uuid::new_v4()
        })
        .await
        .is_ok());
    assert!(matches!(
        store
            .add_seller(AddSeller {
                user: owner,
                tenant: id,
                target: fixture(3),
                key,
                request_id: Uuid::new_v4()
            })
            .await,
        Err(StoreError::Conflict)
    ));
    assert!(matches!(
        store
            .add_seller(AddSeller {
                user: winner.user_id,
                tenant: id,
                target: fixture(3),
                key: Uuid::new_v4(),
                request_id: Uuid::new_v4()
            })
            .await,
        Err(StoreError::Forbidden)
    ));
    assert!(matches!(
        store.get(fixture(3), id).await,
        Err(StoreError::NotFound)
    ));
    let tx = begin_identity(&mut client, fixture(3)).await.unwrap();
    for table in ["member_capacity", "membership_requests"] {
        let row=tx.query_one("SELECT c.relrowsecurity,c.relforcerowsecurity,r.rolname FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace JOIN pg_roles r ON r.oid=c.relowner WHERE n.nspname='liveventas_private' AND c.relname=$1",&[&table]).await.unwrap();
        assert!(row.get::<_, bool>(0) && row.get::<_, bool>(1));
        assert_eq!(row.get::<_, &str>(2), "liveventas_migrator");
        for role in ["anon", "authenticated"] {
            assert!(!tx
                .query_one(
                    "SELECT has_table_privilege($1,$2,'SELECT,INSERT,UPDATE,DELETE')",
                    &[&role, &format!("liveventas_private.{table}")]
                )
                .await
                .unwrap()
                .get::<_, bool>(0));
        }
    }
    assert_eq!(
        tx.query_one(
            &format!(
                "SELECT count(*) FROM liveventas_private.member_capacity WHERE tenant_id='{id}'"
            ),
            &[]
        )
        .await
        .unwrap()
        .get::<_, i64>(0),
        0
    );
    assert_eq!(tx.execute(&format!("UPDATE liveventas_private.member_capacity SET active_members=1 WHERE tenant_id='{id}'"),&[]).await.unwrap(),0);
    assert_eq!(
        tx.query_one(
            "SELECT count(*) FROM liveventas_private.membership_requests",
            &[]
        )
        .await
        .unwrap()
        .get::<_, i64>(0),
        0
    );
    tx.rollback().await.unwrap();
}
