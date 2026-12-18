#![cfg(feature = "native")]

#[allow(dead_code)]
mod support;

use liveventas_application::{
    operator::{ActivatePeriod, OperatorStore, PaidPlan},
    StoreError,
};
use liveventas_persistence::{begin_identity, operator::PgOperator};
use support::{admin, connect, connect_role, tenant, user};
use uuid::Uuid;

fn access(operator: Uuid, factor: Option<Uuid>) {
    let status = if factor.is_some() {
        "ACTIVE"
    } else {
        "INACTIVE"
    };
    let factor = factor.map(|id| id.to_string()).unwrap_or_default();
    let sql = include_str!("../../../xtask/sql/operator_access.sql");
    assert!(admin(&format!(
        "BEGIN;\n\\set operator_user {operator}\n\\set operator_status {status}\n\\set operator_factor '{factor}'\n{sql}\nCOMMIT;"
    ))
    .lines()
    .any(|line| line == "1"));
}

#[tokio::test(flavor = "current_thread")]
async fn operator_has_limited_grants_and_activation_rolls_back_with_audit() {
    let tenant = tenant().await;
    let operator = user(4);
    let factor = Uuid::new_v4();
    admin(&format!(
        "INSERT INTO auth.mfa_factors(id,user_id,factor_type,status,created_at,updated_at)
         SELECT '{factor}',id,'totp','verified',now(),now() FROM auth.users
         WHERE id='{operator}' AND raw_app_meta_data->>'liveventas_fixture'='true'"
    ));
    access(operator, Some(factor));
    let mut commerce = connect().await;
    let tx = begin_identity(&mut commerce, user(1)).await.unwrap();
    for sql in [
        "SET LOCAL ROLE liveventas_operator",
        "SELECT user_id FROM liveventas_private.operator_memberships",
        "SELECT key FROM liveventas_private.operator_subscription_activations",
        "INSERT INTO liveventas_private.subscription_periods(tenant_id,plan_code,starts_at,ends_at) SELECT tenant_id,'PRO',now(),now()+interval '1 day' FROM liveventas_private.subscriptions LIMIT 1",
    ] {
        tx.batch_execute("SAVEPOINT permission_check").await.unwrap();
        assert_eq!(tx.batch_execute(sql).await.unwrap_err().code().unwrap().code(), "42501");
        tx.batch_execute("ROLLBACK TO SAVEPOINT permission_check; RELEASE SAVEPOINT permission_check")
            .await.unwrap();
    }
    tx.rollback().await.unwrap();

    let mut client = connect_role("liveventas_operator", "operator.password").await;
    for identity in [user(1), user(3)] {
        assert!(matches!(
            PgOperator::access(&mut client, identity).await,
            Err(StoreError::Forbidden)
        ));
    }
    let tx = begin_identity(&mut client, operator).await.unwrap();
    for sql in [
        "SELECT id FROM liveventas_private.customers",
        "SELECT id FROM liveventas_private.orders",
        "SELECT id FROM liveventas_private.payment_entries",
        "SELECT user_id FROM liveventas_private.memberships",
        "SELECT created_by FROM liveventas_private.tenants",
        "SELECT sku FROM liveventas_private.variants",
        "UPDATE liveventas_private.operator_memberships SET status='ACTIVE'",
        "DELETE FROM liveventas_private.operator_subscription_activations",
    ] {
        tx.batch_execute("SAVEPOINT permission_check")
            .await
            .unwrap();
        assert_eq!(
            tx.batch_execute(sql)
                .await
                .unwrap_err()
                .code()
                .unwrap()
                .code(),
            "42501"
        );
        tx.batch_execute(
            "ROLLBACK TO SAVEPOINT permission_check; RELEASE SAVEPOINT permission_check",
        )
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();
    assert!(client
        .query("SELECT id FROM liveventas_private.tenants", &[])
        .await
        .unwrap()
        .is_empty());

    let request_id = Uuid::new_v4();
    let key = Uuid::new_v4();
    let command = |key, plan| ActivatePeriod {
        user: operator,
        tenant,
        plan,
        key,
        request_id,
    };
    let grant = PgOperator::access(&mut client, operator).await.unwrap();
    assert_eq!(grant.factor, factor);
    let mut store = PgOperator::new(&mut client, grant.revision);
    let result = store.activate(command(key, PaidPlan::Pro)).await.unwrap();
    assert_eq!(
        store.activate(command(key, PaidPlan::Pro)).await.unwrap(),
        result
    );
    assert_eq!(result.operator_id, Some(operator));
    assert_eq!(result.request_id, Some(request_id));
    assert_eq!(
        store
            .activate(command(Uuid::new_v4(), PaidPlan::Business))
            .await,
        Err(StoreError::Conflict)
    );
    assert_eq!(
        store.history(operator, tenant, None, 5).await.unwrap(),
        vec![result]
    );
    assert_eq!(
        admin(&format!(
        "SELECT count(*) FROM liveventas_private.subscription_periods WHERE tenant_id='{tenant}'"
    ))
        .trim(),
        "1"
    );

    access(operator, None);
    assert_eq!(
        store.activate(command(key, PaidPlan::Pro)).await,
        Err(StoreError::Forbidden)
    );
    assert!(matches!(
        store.history(operator, tenant, None, 5).await,
        Err(StoreError::Forbidden)
    ));
    access(operator, Some(factor));
    assert_eq!(
        store.activate(command(key, PaidPlan::Pro)).await,
        Err(StoreError::Forbidden)
    );
    access(operator, None);
}
