mod support;
use liveventas_persistence::begin_identity;
use support::*;
use uuid::Uuid;

const TABLES: [&str; 7] = [
    "products",
    "variants",
    "inventory",
    "stock_movements",
    "customers",
    "catalog_requests",
    "variant_price_changes",
];

#[tokio::test(flavor = "current_thread")]
async fn private_catalog_tables_force_rls_and_deny_public_grants() {
    let mut c = connect().await;
    let tx = begin_identity(&mut c, user(1)).await.unwrap();
    for table in TABLES {
        let row=tx.query_one("SELECT c.relrowsecurity,c.relforcerowsecurity,r.rolname FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace JOIN pg_roles r ON r.oid=c.relowner WHERE n.nspname='liveventas_private' AND c.relname=$1",&[&table]).await.expect("Migración catálogo requerida");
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
        assert!(!tx.query_one("SELECT EXISTS(SELECT 1 FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace CROSS JOIN LATERAL aclexplode(c.relacl) a WHERE n.nspname='liveventas_private' AND c.relname=$1 AND a.grantee=0)",&[&table]).await.unwrap().get::<_,bool>(0));
    }
    let row=tx.query_one("SELECT rolsuper,rolbypassrls,rolcreaterole,rolcreatedb FROM pg_roles WHERE rolname=current_user",&[]).await.unwrap();
    for i in 0..4 {
        assert!(!row.get::<_, bool>(i));
    }
    tx.rollback().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn catalog_identity_is_transaction_local_and_seller_cannot_write_stock() {
    let tenant = tenant().await;
    seller(tenant);
    let product = Uuid::new_v4();
    let variant = Uuid::new_v4();
    let mut c = connect().await;
    let tx = begin_identity(&mut c, user(1)).await.unwrap();
    tx.batch_execute(&format!("INSERT INTO liveventas_private.products(id,tenant_id,name) VALUES('{product}','{tenant}','Sintético'); INSERT INTO liveventas_private.variants(id,tenant_id,product_id,sku,size,color,price_minor) VALUES('{variant}','{tenant}','{product}','SKU-1','M','Azul',4990); INSERT INTO liveventas_private.inventory(tenant_id,variant_id) VALUES('{tenant}','{variant}');")).await.unwrap();
    tx.commit().await.unwrap();
    for actor in [user(2), user(4), user(3)] {
        let tx = begin_identity(&mut c, actor).await.unwrap();
        let expected = if actor == user(3) { 1 } else { 0 };
        for table in ["products", "variants", "inventory"] {
            assert_eq!(tx.query_one(&format!("SELECT count(*) FROM liveventas_private.{table} WHERE tenant_id='{tenant}'"),&[]).await.unwrap().get::<_,i64>(0),expected);
        }
        assert_eq!(
            tx.execute(
                &format!(
                    "UPDATE liveventas_private.inventory SET on_hand=1 WHERE tenant_id='{tenant}'"
                ),
                &[]
            )
            .await
            .unwrap(),
            0
        );
        tx.rollback().await.unwrap();
    }
    for table in TABLES {
        assert_eq!(
            c.query_one(
                &format!("SELECT count(*) FROM liveventas_private.{table}"),
                &[]
            )
            .await
            .unwrap()
            .get::<_, i64>(0),
            0
        );
    }
    assert!(c
        .query_one(
            "SELECT nullif(current_setting('liveventas.user_id',true),'')",
            &[]
        )
        .await
        .unwrap()
        .get::<_, Option<String>>(0)
        .is_none());
    let tx = begin_identity(&mut c, user(3)).await.unwrap();
    code(
        tx.batch_execute(&format!(
            "INSERT INTO liveventas_private.products(id,tenant_id,name) VALUES('{}','{tenant}','Prohibido');",
            Uuid::new_v4()
        ))
        .await
        .unwrap_err(),
        "42501",
    );
    tx.rollback().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn column_grants_and_composite_foreign_keys_protect_inventory_history() {
    let a = tenant().await;
    let b = tenant().await;
    let product = Uuid::new_v4();
    let variant = Uuid::new_v4();
    let mut c = connect().await;
    let tx = begin_identity(&mut c, user(1)).await.unwrap();
    tx.batch_execute(&format!("INSERT INTO liveventas_private.products(id,tenant_id,name) VALUES('{product}','{a}','Prueba FK'); INSERT INTO liveventas_private.variants(id,tenant_id,product_id,sku,size,color,price_minor) VALUES('{variant}','{a}','{product}','FK-1','M','Azul',0); INSERT INTO liveventas_private.inventory(tenant_id,variant_id) VALUES('{a}','{variant}');")).await.unwrap();
    tx.commit().await.unwrap();
    for (sql,state) in [
        (format!("INSERT INTO liveventas_private.variants(id,tenant_id,product_id,sku,size,color,price_minor) VALUES('{}','{b}','{product}','FK-2','S','Rojo',0)",Uuid::new_v4()),"23503"),
        (format!("INSERT INTO liveventas_private.inventory(tenant_id,variant_id) VALUES('{b}','{variant}')"),"23503"),
        (format!("UPDATE liveventas_private.inventory SET on_hand=-1 WHERE tenant_id='{a}'"),"42501"),
        (format!("UPDATE liveventas_private.inventory SET reserved=1 WHERE tenant_id='{a}'"),"42501"),
        (format!("UPDATE liveventas_private.variants SET price_minor=1 WHERE tenant_id='{a}'"),"42501"),
        (format!("INSERT INTO liveventas_private.variants(id,tenant_id,product_id,sku,size,color,price_minor) VALUES('{}','{a}','{product}','NEGATIVE','S','Rojo',-1)",Uuid::new_v4()),"23514"),
        (format!("INSERT INTO liveventas_private.variants(id,tenant_id,product_id,sku,size,color,price_minor) VALUES('{}','{a}','{product}','minúscula','S','Rojo',1)",Uuid::new_v4()),"23514"),
        (format!("INSERT INTO liveventas_private.stock_movements(id,tenant_id,variant_id,delta_on_hand,resulting_on_hand,resulting_reserved,reason,actor_id,request_id) VALUES('{}','{b}','{variant}',1,1,0,'Conteo','{}','{}')",Uuid::new_v4(),user(1),Uuid::new_v4()),"42501"),
        (format!("DELETE FROM liveventas_private.variants WHERE tenant_id='{a}'"),"42501"),
        ("UPDATE liveventas_private.stock_movements SET reason='otro'".into(),"42501"),
        ("DELETE FROM liveventas_private.stock_movements".into(),"42501"),
        ("UPDATE liveventas_private.catalog_requests SET request_hash=repeat('0',64)".into(),"42501"),
        ("DELETE FROM liveventas_private.catalog_requests".into(),"42501"),
    ] {
        let tx=begin_identity(&mut c,user(1)).await.unwrap();
        code(tx.batch_execute(&sql).await.unwrap_err(),state);
        tx.rollback().await.unwrap();
    }
}

use liveventas_application::{catalog::*, StoreError};
use liveventas_domain::{
    catalog::{PriceMinor, ProductName, Sku, VariantLabel},
    inventory::AdjustmentReason,
};
use liveventas_persistence::catalog::PgCatalog;

fn actor(tenant: Uuid) -> CatalogActor {
    CatalogActor {
        user: user(1),
        tenant,
        key: Uuid::new_v4(),
        request_id: Uuid::new_v4(),
    }
}
fn create(tenant: Uuid, sku: &str) -> CreateVariant {
    CreateVariant {
        actor: actor(tenant),
        id: Uuid::new_v4(),
        product: ProductTarget::New {
            id: Uuid::new_v4(),
            name: ProductName::new("Prenda sintética").unwrap(),
        },
        input: VariantInput {
            sku: Sku::new(sku).unwrap(),
            size: VariantLabel::new("M").unwrap(),
            color: VariantLabel::new("Azul").unwrap(),
            price: PriceMinor::new(4990).unwrap(),
        },
    }
}
fn adjustment(tenant: Uuid, variant: Uuid, delta: i64) -> AdjustStock {
    AdjustStock {
        actor: actor(tenant),
        variant,
        id: Uuid::new_v4(),
        delta,
        reason: AdjustmentReason::new("Conteo sintético").unwrap(),
    }
}

#[tokio::test(flavor = "current_thread")]
async fn creation_replays_original_snapshot_and_duplicate_sku_rolls_back() {
    let t = tenant().await;
    let mut c = connect().await;
    let mut store = PgCatalog::new(&mut c);
    let command = create(t, " polo-1 ");
    let first = store.create_variant(command.clone()).await.unwrap();
    assert_eq!(first.sku, "POLO-1");
    assert_eq!(first.balance.available(), 0);
    store
        .adjust_stock(adjustment(t, first.id, 5))
        .await
        .unwrap();
    let mut retry = create(t, "POLO-1");
    retry.actor.key = command.actor.key;
    assert_eq!(store.create_variant(retry).await.unwrap(), first);
    let mut different = command.clone();
    different.input.sku = Sku::new("OTRO").unwrap();
    assert_eq!(
        store.create_variant(different).await,
        Err(StoreError::Conflict)
    );
    assert_eq!(
        store.create_variant(create(t, "POLO-1")).await,
        Err(StoreError::Conflict)
    );
    assert_eq!(
        admin(&format!(
            "SELECT count(*) FROM liveventas_private.products WHERE tenant_id='{t}';"
        ))
        .trim(),
        "1"
    );
    let mut add = create(t, "POLO-2");
    add.product = ProductTarget::Existing {
        id: first.product_id,
    };
    assert_eq!(
        store.create_variant(add).await.unwrap().product_id,
        first.product_id
    );
    let other = tenant().await;
    assert!(store.create_variant(create(other, "POLO-1")).await.is_ok());
    let mut cross = create(other, "CROSS");
    cross.product = ProductTarget::Existing {
        id: first.product_id,
    };
    assert_eq!(store.create_variant(cross).await, Err(StoreError::NotFound));
}

#[tokio::test(flavor = "current_thread")]
async fn final_free_slot_is_atomic_and_activation_uses_same_quota_lock() {
    let t = tenant().await;
    let mut c = connect().await;
    let mut first = None;
    for n in 0..19 {
        let value = PgCatalog::new(&mut c)
            .create_variant(create(t, &format!("Q-{n}")))
            .await
            .unwrap();
        first.get_or_insert(value);
    }
    let mut a = connect().await;
    let mut b = connect().await;
    let mut sa = PgCatalog::new(&mut a);
    let mut sb = PgCatalog::new(&mut b);
    let (a, b) = tokio::join!(
        sa.create_variant(create(t, "LAST-A")),
        sb.create_variant(create(t, "LAST-B"))
    );
    assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
    assert!(matches!(
        (&a, &b),
        (Ok(_), Err(StoreError::Capacity)) | (Err(StoreError::Capacity), Ok(_))
    ));
    let first = first.unwrap();
    PgCatalog::new(&mut c)
        .set_active(SetVariantActive {
            actor: actor(t),
            variant: first.id,
            active: false,
        })
        .await
        .unwrap();
    assert_eq!(
        PgCatalog::new(&mut c)
            .create_variant(create(t, "Q-0"))
            .await,
        Err(StoreError::Conflict)
    );
    let replacement = PgCatalog::new(&mut c)
        .create_variant(create(t, "REPLACEMENT"))
        .await
        .unwrap();
    assert_eq!(
        PgCatalog::new(&mut c)
            .set_active(SetVariantActive {
                actor: actor(t),
                variant: first.id,
                active: true
            })
            .await,
        Err(StoreError::Capacity)
    );
    PgCatalog::new(&mut c)
        .set_active(SetVariantActive {
            actor: actor(t),
            variant: replacement.id,
            active: false,
        })
        .await
        .unwrap();
    let active = SetVariantActive {
        actor: actor(t),
        variant: first.id,
        active: true,
    };
    let result = PgCatalog::new(&mut c)
        .set_active(active.clone())
        .await
        .unwrap();
    assert_eq!(
        PgCatalog::new(&mut c).set_active(active).await.unwrap(),
        result
    );
    assert_eq!(
        admin(&format!(
            "SELECT count(*) FROM liveventas_private.variants WHERE tenant_id='{t}' AND active;"
        ))
        .trim(),
        "20"
    );
    assert_eq!(
        admin(&format!(
            "SELECT count(*) FROM liveventas_private.products WHERE tenant_id='{t}';"
        ))
        .trim(),
        "21"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn adjustment_respects_reserved_and_replays_snapshot_without_new_movement() {
    let t = tenant().await;
    let mut c = connect().await;
    let v = PgCatalog::new(&mut c)
        .create_variant(create(t, "RESERVED"))
        .await
        .unwrap();
    // Únicamente fixture creada en esta prueba, con propietario sintético verificado por tenant().
    admin(&format!("UPDATE liveventas_private.inventory SET on_hand=5,reserved=3 WHERE tenant_id='{t}' AND variant_id='{}';",v.id));
    assert_eq!(
        PgCatalog::new(&mut c)
            .adjust_stock(adjustment(t, v.id, -3))
            .await,
        Err(StoreError::Conflict)
    );
    assert_eq!(
        PgCatalog::new(&mut c)
            .adjust_stock(adjustment(t, v.id, 0))
            .await,
        Err(StoreError::Invalid)
    );
    let command = adjustment(t, v.id, -2);
    let result = PgCatalog::new(&mut c)
        .adjust_stock(command.clone())
        .await
        .unwrap();
    assert_eq!(result.balance.on_hand(), 3);
    assert_eq!(result.balance.reserved(), 3);
    PgCatalog::new(&mut c)
        .adjust_stock(adjustment(t, v.id, 4))
        .await
        .unwrap();
    let mut retry = command.clone();
    retry.id = Uuid::new_v4();
    retry.actor.request_id = Uuid::new_v4();
    assert_eq!(
        PgCatalog::new(&mut c).adjust_stock(retry).await.unwrap(),
        result
    );
    let mut conflict = command;
    conflict.delta = -1;
    assert_eq!(
        PgCatalog::new(&mut c).adjust_stock(conflict).await,
        Err(StoreError::Conflict)
    );
    assert_eq!(
        admin(&format!(
            "SELECT count(*) FROM liveventas_private.stock_movements WHERE tenant_id='{t}';"
        ))
        .trim(),
        "2"
    );
    admin(&format!("UPDATE liveventas_private.inventory SET on_hand=9223372036854775807 WHERE tenant_id='{t}';"));
    assert_eq!(
        PgCatalog::new(&mut c)
            .adjust_stock(adjustment(t, v.id, 1))
            .await,
        Err(StoreError::Conflict)
    );
}

#[tokio::test(flavor = "current_thread")]
async fn concurrent_removal_has_one_winner_and_no_lost_stock() {
    let t = tenant().await;
    let mut c = connect().await;
    let v = PgCatalog::new(&mut c)
        .create_variant(create(t, "RACE"))
        .await
        .unwrap();
    PgCatalog::new(&mut c)
        .adjust_stock(adjustment(t, v.id, 1))
        .await
        .unwrap();
    let mut a = connect().await;
    let mut b = connect().await;
    let mut sa = PgCatalog::new(&mut a);
    let mut sb = PgCatalog::new(&mut b);
    let (a, b) = tokio::join!(
        sa.adjust_stock(adjustment(t, v.id, -1)),
        sb.adjust_stock(adjustment(t, v.id, -1))
    );
    assert!(matches!(
        (&a, &b),
        (Ok(_), Err(StoreError::Conflict)) | (Err(StoreError::Conflict), Ok(_))
    ));
    assert_eq!(
        admin(&format!(
            "SELECT on_hand FROM liveventas_private.inventory WHERE tenant_id='{t}';"
        ))
        .trim(),
        "0"
    );
    assert_eq!(
        admin(&format!(
            "SELECT count(*) FROM liveventas_private.stock_movements WHERE tenant_id='{t}';"
        ))
        .trim(),
        "2"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn failures_roll_back_catalog_stock_audit_and_idempotency_together() {
    let t = tenant().await;
    let mut c = connect().await;
    assert_eq!(
        PgCatalog::new(&mut c)
            .fail_after_write()
            .create_variant(create(t, "FAIL"))
            .await,
        Err(StoreError::Unavailable)
    );
    for table in ["products", "variants", "inventory", "catalog_requests"] {
        assert_eq!(
            admin(&format!(
                "SELECT count(*) FROM liveventas_private.{table} WHERE tenant_id='{t}';"
            ))
            .trim(),
            "0"
        );
    }
    let v = PgCatalog::new(&mut c)
        .create_variant(create(t, "OK"))
        .await
        .unwrap();
    let command = adjustment(t, v.id, 2);
    assert_eq!(
        PgCatalog::new(&mut c)
            .fail_after_write()
            .adjust_stock(command.clone())
            .await,
        Err(StoreError::Unavailable)
    );
    assert_eq!(
        admin(&format!(
            "SELECT on_hand FROM liveventas_private.inventory WHERE tenant_id='{t}';"
        ))
        .trim(),
        "0"
    );
    assert_eq!(
        admin(&format!(
            "SELECT count(*) FROM liveventas_private.stock_movements WHERE tenant_id='{t}';"
        ))
        .trim(),
        "0"
    );
    assert_eq!(
        admin(&format!(
            "SELECT count(*) FROM liveventas_private.catalog_requests WHERE tenant_id='{t}';"
        ))
        .trim(),
        "1"
    );
    assert_eq!(
        admin(&format!(
            "SELECT count(*) FROM liveventas_private.audit_events WHERE tenant_id='{t}';"
        ))
        .trim(),
        "2"
    );
    assert!(PgCatalog::new(&mut c).adjust_stock(command).await.is_ok());
}

#[tokio::test(flavor = "current_thread")]
async fn role_tenant_and_revocation_are_checked_before_replay() {
    let t = tenant().await;
    seller(t);
    let mut c = connect().await;
    let command = create(t, "ROLE");
    let v = PgCatalog::new(&mut c)
        .create_variant(command.clone())
        .await
        .unwrap();
    for (user, expected) in [
        (user(3), StoreError::Forbidden),
        (user(2), StoreError::NotFound),
        (user(4), StoreError::NotFound),
    ] {
        let mut adjustment = adjustment(t, v.id, 1);
        adjustment.actor.user = user;
        assert_eq!(
            PgCatalog::new(&mut c).adjust_stock(adjustment).await,
            Err(expected)
        );
    }
    PgCatalog::new(&mut c)
        .set_active(SetVariantActive {
            actor: actor(t),
            variant: v.id,
            active: false,
        })
        .await
        .unwrap();
    assert_eq!(
        PgCatalog::new(&mut c)
            .adjust_stock(adjustment(t, v.id, 1))
            .await,
        Err(StoreError::Conflict)
    );
    admin(&format!("UPDATE liveventas_private.memberships SET status='INACTIVE' WHERE tenant_id='{t}' AND user_id='{}';",user(1)));
    assert_eq!(
        PgCatalog::new(&mut c).create_variant(command).await,
        Err(StoreError::NotFound)
    );
    assert!(c
        .query_one(
            "SELECT nullif(current_setting('liveventas.user_id',true),'')",
            &[]
        )
        .await
        .unwrap()
        .get::<_, Option<String>>(0)
        .is_none());
}

#[tokio::test(flavor = "current_thread")]
async fn simultaneous_retries_create_one_result_and_one_stock_movement() {
    let t = tenant().await;
    let mut a = connect().await;
    let mut b = connect().await;
    // Aun con un default más fuerte en una conexión, begin_identity fija READ COMMITTED.
    a.batch_execute("SET default_transaction_isolation='repeatable read'")
        .await
        .unwrap();
    let mut sa = PgCatalog::new(&mut a);
    let mut sb = PgCatalog::new(&mut b);
    let command = create(t, "SAME-KEY");
    let mut retry = create(t, "same-key");
    retry.actor.key = command.actor.key;
    let (first, second) = tokio::join!(sa.create_variant(command), sb.create_variant(retry));
    let result = first.unwrap();
    assert_eq!(second.unwrap(), result);
    let command = adjustment(t, result.id, 1);
    let mut retry = command.clone();
    retry.id = Uuid::new_v4();
    retry.actor.request_id = Uuid::new_v4();
    let (first, second) = tokio::join!(sa.adjust_stock(command), sb.adjust_stock(retry));
    assert_eq!(first.unwrap(), second.unwrap());
    assert_eq!(
        admin(&format!(
            "SELECT count(*) FROM liveventas_private.products WHERE tenant_id='{t}';"
        ))
        .trim(),
        "1"
    );
    assert_eq!(
        admin(&format!(
            "SELECT count(*) FROM liveventas_private.stock_movements WHERE tenant_id='{t}';"
        ))
        .trim(),
        "1"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn all_catalog_rows_are_hidden_across_tenants_and_customer_insert_is_member_only() {
    let t = tenant().await;
    seller(t);
    let mut c = connect().await;
    let v = PgCatalog::new(&mut c)
        .create_variant(create(t, "HIDDEN"))
        .await
        .unwrap();
    PgCatalog::new(&mut c)
        .set_price(SetVariantPrice {
            actor: actor(t),
            variant: v.id,
            price: PriceMinor::new(5500).unwrap(),
        })
        .await
        .unwrap();
    PgCatalog::new(&mut c)
        .adjust_stock(adjustment(t, v.id, 1))
        .await
        .unwrap();
    let tx = begin_identity(&mut c, user(3)).await.unwrap();
    tx.batch_execute(&format!("INSERT INTO liveventas_private.customers(id,tenant_id,channel,handle) VALUES('{}','{t}','MANUAL','cliente-sintetico');",Uuid::new_v4())).await.unwrap();
    tx.commit().await.unwrap();
    for person in [user(1), user(2), user(4)] {
        let tx = begin_identity(&mut c, person).await.unwrap();
        for table in TABLES {
            let n = tx
                .query_one(
                    &format!(
                        "SELECT count(*) FROM liveventas_private.{table} WHERE tenant_id='{t}'"
                    ),
                    &[],
                )
                .await
                .unwrap()
                .get::<_, i64>(0);
            if person == user(1) {
                assert!(n > 0);
            } else {
                assert_eq!(n, 0);
            }
        }
        tx.rollback().await.unwrap();
    }
    for person in [user(2), user(4)] {
        let tx = begin_identity(&mut c, person).await.unwrap();
        code(tx.batch_execute(&format!("INSERT INTO liveventas_private.customers(id,tenant_id,channel,handle) VALUES('{}','{t}','MANUAL','invisible');",Uuid::new_v4())).await.unwrap_err(),"42501");
        tx.rollback().await.unwrap();
    }
}

#[tokio::test(flavor = "current_thread")]
async fn creation_and_reactivation_compete_for_the_same_last_slot() {
    let t = tenant().await;
    let mut c = connect().await;
    let inactive = PgCatalog::new(&mut c)
        .create_variant(create(t, "INACTIVE"))
        .await
        .unwrap();
    PgCatalog::new(&mut c)
        .set_active(SetVariantActive {
            actor: actor(t),
            variant: inactive.id,
            active: false,
        })
        .await
        .unwrap();
    for n in 0..19 {
        PgCatalog::new(&mut c)
            .create_variant(create(t, &format!("ACTIVE-{n}")))
            .await
            .unwrap();
    }
    let mut a = connect().await;
    let mut b = connect().await;
    let mut sa = PgCatalog::new(&mut a);
    let mut sb = PgCatalog::new(&mut b);
    let (a, b) = tokio::join!(
        sa.set_active(SetVariantActive {
            actor: actor(t),
            variant: inactive.id,
            active: true
        }),
        sb.create_variant(create(t, "NEW-LAST"))
    );
    assert!(matches!(
        (&a, &b),
        (Ok(_), Err(StoreError::Capacity)) | (Err(StoreError::Capacity), Ok(_))
    ));
    assert_eq!(
        admin(&format!(
            "SELECT count(*) FROM liveventas_private.variants WHERE tenant_id='{t}' AND active;"
        ))
        .trim(),
        "20"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn concurrent_customer_alias_is_unique_and_revoked_seller_cannot_replay() {
    use liveventas_domain::customers::{Channel, CustomerInput};
    let t = tenant().await;
    seller(t);
    let mut owner = connect().await;
    let mut assistant = connect().await;
    let make = |user, alias| {
        let mut actor = actor(t);
        actor.user = user;
        CreateCustomer {
            actor,
            id: Uuid::new_v4(),
            input: CustomerInput::new("MANUAL", alias, None, Some("Contacto sintético")).unwrap(),
        }
    };
    let a = make(user(1), "@ÁNA");
    let b = make(user(3), " @ána ");
    let mut a_store = PgCatalog::new(&mut owner);
    let mut b_store = PgCatalog::new(&mut assistant);
    let (a_result, b_result) = tokio::join!(a_store.create_customer(a), b_store.create_customer(b));
    assert!(matches!(
        (&a_result, &b_result),
        (Ok(_), Err(StoreError::Conflict)) | (Err(StoreError::Conflict), Ok(_))
    ));
    let seller_command = make(user(3), "propio");
    let saved = b_store
        .create_customer(seller_command.clone())
        .await
        .unwrap();
    assert!(b_store
        .create_customer(seller_command.clone())
        .await
        .is_ok_and(|row| row == saved));
    let search = || CustomerSearch {
        page: CatalogPage {
            after: Uuid::nil(),
            limit: 20,
        },
        channel: Some(Channel::Manual),
        filter: CustomerFilter::Exact("@Ána".into()),
    };
    assert_eq!(
        b_store
            .list_customers(user(3), t, search())
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(matches!(
        a_store.list_customers(user(2), t, search()).await,
        Err(StoreError::NotFound)
    ));
    admin(&format!("UPDATE liveventas_private.memberships SET status='INACTIVE' WHERE tenant_id='{t}' AND user_id='{}';",user(3)));
    assert!(matches!(
        b_store.create_customer(seller_command).await,
        Err(StoreError::NotFound)
    ));
}

#[tokio::test(flavor = "current_thread")]
async fn price_changes_are_serialized_audited_and_replayed() {
    let shop = tenant().await;
    let other = tenant().await;
    seller(shop);
    let mut a = connect().await;
    let mut b = connect().await;
    let mut left = PgCatalog::new(&mut a);
    let mut right = PgCatalog::new(&mut b);
    let variant = left
        .create_variant(create(shop, "PRECIO-1"))
        .await
        .unwrap()
        .id;
    let change = |actor, cents| SetVariantPrice {
        actor,
        variant,
        price: PriceMinor::new(cents).unwrap(),
    };
    let first = change(actor(shop), 6000);
    let (written, duplicate) = tokio::join!(left.set_price(first), right.set_price(first));
    let written = written.unwrap();
    assert_eq!(duplicate.unwrap(), written);
    assert_eq!(
        (written.previous_price_minor, written.price_minor),
        (4990, 6000)
    );
    assert_eq!(
        left.set_price(change(first.actor, 7000)).await,
        Err(StoreError::Conflict)
    );
    let mut seller_actor = actor(shop);
    seller_actor.user = user(3);
    assert_eq!(
        left.set_price(change(seller_actor, 0)).await,
        Err(StoreError::Forbidden)
    );
    assert_eq!(
        left.set_price(change(actor(other), 0)).await,
        Err(StoreError::NotFound)
    );

    let zero = left.set_price(change(actor(shop), 0)).await.unwrap();
    assert_eq!((zero.previous_price_minor, zero.price_minor), (6000, 0));
    assert_eq!(left.set_price(first).await.unwrap(), written);
    assert_eq!(
        left.set_price(change(actor(shop), 0)).await,
        Err(StoreError::Conflict)
    );
    assert_eq!(
        left.list_variants(
            user(3),
            shop,
            VariantSearch {
                page: CatalogPage {
                    after: Uuid::nil(),
                    limit: 20
                },
                active: true,
                query: "PRECIO-1".into(),
            }
        )
        .await
        .unwrap()
        .items[0]
            .price_minor,
        0
    );

    let mut collision = actor(shop);
    collision.request_id = first.actor.request_id;
    assert_eq!(
        left.set_price(change(collision, 500)).await,
        Err(StoreError::Conflict)
    );
    assert_eq!(
        admin(&format!(
            "SELECT c.revision,c.previous_price_minor,c.price_minor,a.event_type
             FROM liveventas_private.variant_price_changes c JOIN liveventas_private.audit_events a ON a.id=c.request_id
             WHERE c.tenant_id='{shop}' AND c.variant_id='{variant}' ORDER BY c.revision"
        )).trim(),
        "1|4990|6000|SET_VARIANT_PRICE\n2|6000|0|SET_VARIANT_PRICE"
    );

    let tx = begin_identity(&mut a, user(1)).await.unwrap();
    let insert = "INSERT INTO liveventas_private.variant_price_changes
        (tenant_id,variant_id,actor_id,key,request_id,revision,previous_price_minor,price_minor)
        VALUES($1::text::uuid,$2::text::uuid,$3::text::uuid,gen_random_uuid(),gen_random_uuid(),3,0,9000)";
    code(
        tx.execute(
            insert,
            &[
                &shop.to_string(),
                &variant.to_string(),
                &user(1).to_string(),
            ],
        )
        .await
        .unwrap_err(),
        "42501",
    );
    tx.rollback().await.unwrap();
    let tx = begin_identity(&mut a, user(2)).await.unwrap();
    let count: i64 = tx
        .query_one(
            "SELECT count(*) FROM liveventas_private.variant_price_changes",
            &[],
        )
        .await
        .unwrap()
        .get(0);
    assert_eq!(count, 0);
    tx.rollback().await.unwrap();
}
