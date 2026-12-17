mod support;

use liveventas_application::{
    live::{CloseLive, LiveActor, LivePage, LiveStore, StartLive},
    StoreError,
};
use liveventas_domain::sales::{LiveChannel, LiveLabel};
use liveventas_persistence::{begin_identity, live::PgLive};
use support::{admin, code, connect, seller, tenant, user};
use uuid::Uuid;

fn actor(tenant: Uuid, user: Uuid) -> LiveActor {
    LiveActor {
        tenant,
        user,
        key: Uuid::new_v4(),
        request_id: Uuid::new_v4(),
    }
}

fn start(tenant: Uuid, user: Uuid, label: &str) -> StartLive {
    StartLive {
        actor: actor(tenant, user),
        id: Uuid::new_v4(),
        channel: LiveChannel::TikTok,
        label: LiveLabel::new(label).unwrap(),
    }
}

fn page(open: Option<bool>) -> LivePage {
    LivePage {
        after: Uuid::nil(),
        limit: 10,
        open,
    }
}

#[tokio::test(flavor = "current_thread")]
async fn owner_and_seller_share_session_and_replay_original_results() {
    let tenant = tenant().await;
    seller(tenant);
    let mut c = connect().await;
    let mut live = PgLive::new(&mut c);
    let command = start(tenant, user(3), "  Domingo  ");
    let started = live.start(command.clone()).await.unwrap();
    assert_eq!(started.label, "Domingo");
    assert_eq!(started.started_by, user(3));
    assert!(started.closed_at.is_none());
    assert_eq!(
        live.list(user(1), tenant, page(Some(true))).await.unwrap(),
        vec![started.clone()]
    );
    let close = CloseLive {
        actor: actor(tenant, user(1)),
        id: started.id,
    };
    let closed = live.close(close).await.unwrap();
    assert_eq!(closed.closed_by, Some(user(1)));
    assert!(closed.closed_at.as_deref() >= Some(started.started_at.as_str()));
    assert_eq!(live.close(close).await.unwrap(), closed);
    assert_eq!(live.start(command.clone()).await.unwrap(), started);
    let mut mismatch = command;
    mismatch.label = LiveLabel::new("Otro nombre").unwrap();
    assert_eq!(live.start(mismatch).await, Err(StoreError::Conflict));
    assert!(live
        .list(user(3), tenant, page(Some(true)))
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        live.list(user(3), tenant, page(Some(false))).await.unwrap(),
        vec![closed]
    );
    assert_eq!(admin(&format!("SELECT count(*) FROM liveventas_private.audit_events WHERE tenant_id='{tenant}' AND event_type IN ('START_LIVE','CLOSE_LIVE');")).trim(), "2");
}

#[tokio::test(flavor = "current_thread")]
async fn cross_tenant_and_inactive_identity_cannot_see_live_or_replay() {
    let own = tenant().await;
    let mut c = connect().await;
    let mut live = PgLive::new(&mut c);
    let command = start(own, user(1), "Propio");
    let started = live.start(command.clone()).await.unwrap();
    assert_eq!(
        live.list(user(2), own, page(None)).await,
        Err(StoreError::NotFound)
    );
    assert_eq!(
        live.close(CloseLive {
            actor: actor(own, user(2)),
            id: started.id
        })
        .await,
        Err(StoreError::NotFound)
    );
    assert_eq!(
        live.list(user(4), own, page(None)).await,
        Err(StoreError::NotFound)
    );

    for table in ["live_sessions", "live_requests"] {
        let query = format!("SELECT count(*) FROM liveventas_private.{table}");
        assert_eq!(c.query_one(&query, &[]).await.unwrap().get::<_, i64>(0), 0);
        let flags = c.query_one(
            "SELECT c.relrowsecurity,c.relforcerowsecurity,pg_get_userbyid(c.relowner)
             FROM pg_class c JOIN pg_namespace n ON c.relnamespace=n.oid WHERE n.nspname='liveventas_private' AND c.relname=$1",
            &[&table],
        ).await.unwrap();
        assert!(flags.get::<_, bool>(0) && flags.get::<_, bool>(1));
        assert_eq!(flags.get::<_, &str>(2), "liveventas_migrator");
        let grants = c
            .query_one(
                "SELECT has_any_column_privilege('anon',$1,'SELECT,INSERT,UPDATE,REFERENCES'),
                    has_any_column_privilege('authenticated',$1,'SELECT,INSERT,UPDATE,REFERENCES')",
                &[&format!("liveventas_private.{table}")],
            )
            .await
            .unwrap();
        assert!(!grants.get::<_, bool>(0) && !grants.get::<_, bool>(1));
    }
    let tx = begin_identity(&mut c, user(1)).await.unwrap();
    code(
        tx.batch_execute("UPDATE liveventas_private.live_sessions SET label='alterado';")
            .await
            .unwrap_err(),
        "42501",
    );
    tx.rollback().await.unwrap();
    let tx = begin_identity(&mut c, user(1)).await.unwrap();
    code(
        tx.batch_execute("DELETE FROM liveventas_private.live_sessions;")
            .await
            .unwrap_err(),
        "42501",
    );
    tx.rollback().await.unwrap();
    admin(&format!("UPDATE liveventas_private.memberships SET status='INACTIVE' WHERE tenant_id='{own}' AND user_id='{}';",user(1)));
    assert_eq!(
        PgLive::new(&mut c).start(command).await,
        Err(StoreError::NotFound)
    );
}

#[tokio::test(flavor = "current_thread")]
async fn concurrent_start_replay_and_single_close_have_atomic_history() {
    let tenant = tenant().await;
    let mut a = connect().await;
    let mut b = connect().await;
    let mut a = PgLive::new(&mut a);
    let mut b = PgLive::new(&mut b);
    let command = start(tenant, user(1), "Concurrencia");
    let mut retry = command.clone();
    retry.id = Uuid::new_v4();
    retry.actor.request_id = Uuid::new_v4();
    let (left, right) = tokio::join!(a.start(command), b.start(retry));
    let left = left.unwrap();
    assert_eq!(left, right.unwrap());
    let close = CloseLive {
        actor: actor(tenant, user(1)),
        id: left.id,
    };
    let other = CloseLive {
        actor: actor(tenant, user(1)),
        id: left.id,
    };
    let (left, right) = tokio::join!(a.close(close), b.close(other));
    assert!(matches!(
        (left, right),
        (Ok(_), Err(StoreError::Conflict)) | (Err(StoreError::Conflict), Ok(_))
    ));
    assert_eq!(
        admin(&format!(
            "SELECT count(*) FROM liveventas_private.live_requests WHERE tenant_id='{tenant}';"
        ))
        .trim(),
        "2"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn failure_in_audit_rolls_back_session_and_replay_key() {
    let tenant = tenant().await;
    let mut c = connect().await;
    let mut store = PgLive::new(&mut c);
    let first = start(tenant, user(1), "Primera");
    store.start(first.clone()).await.unwrap();
    let mut second = start(tenant, user(1), "Segunda");
    second.actor.request_id = first.actor.request_id;
    assert_eq!(store.start(second.clone()).await, Err(StoreError::Conflict));
    assert_eq!(
        store.list(user(1), tenant, page(None)).await.unwrap().len(),
        1
    );
    second.actor.request_id = Uuid::new_v4();
    assert_eq!(store.start(second).await.unwrap().label, "Segunda");
}
