mod support;

use liveventas_application::{
    catalog::{
        AdjustStock, CatalogActor, CatalogStore, CreateCustomer, CreateVariant, ProductTarget,
        VariantInput,
    },
    live::{CloseLive, LiveActor, LiveStore, StartLive},
    sales::{ConfirmSale, OrderPage, SaleActor, SalesStore},
    StoreError,
};
use liveventas_domain::{
    catalog::{PriceMinor, ProductName, Sku, VariantLabel},
    customers::CustomerInput,
    inventory::AdjustmentReason,
    sales::{Cart, LineItem, LiveChannel, LiveLabel, SaleQuantity},
};
use liveventas_persistence::{begin_identity, catalog::PgCatalog, live::PgLive, sales::PgSales};
use support::{admin, code, connect, seller, tenant, user};
use tokio_postgres::Client;
use uuid::Uuid;

fn catalog_actor(tenant: Uuid) -> CatalogActor {
    CatalogActor {
        tenant,
        user: user(1),
        key: Uuid::new_v4(),
        request_id: Uuid::new_v4(),
    }
}
async fn customer(c: &mut Client, tenant: Uuid) -> Uuid {
    PgCatalog::new(c)
        .create_customer(CreateCustomer {
            actor: catalog_actor(tenant),
            id: Uuid::new_v4(),
            input: CustomerInput::new("MANUAL", "comprador", None, None).unwrap(),
        })
        .await
        .unwrap()
        .id
}

async fn variant(c: &mut Client, tenant: Uuid, sku: &str, stock: i64) -> Uuid {
    let variant = PgCatalog::new(c)
        .create_variant(CreateVariant {
            actor: catalog_actor(tenant),
            id: Uuid::new_v4(),
            product: ProductTarget::New {
                id: Uuid::new_v4(),
                name: ProductName::new("Polo de prueba").unwrap(),
            },
            input: VariantInput {
                sku: Sku::new(sku).unwrap(),
                size: VariantLabel::new("M").unwrap(),
                color: VariantLabel::new("Azul").unwrap(),
                price: PriceMinor::new(4990).unwrap(),
            },
        })
        .await
        .unwrap()
        .id;
    if stock > 0 {
        PgCatalog::new(c)
            .adjust_stock(AdjustStock {
                actor: catalog_actor(tenant),
                id: Uuid::new_v4(),
                variant,
                delta: stock,
                reason: AdjustmentReason::new("Inventario sintético").unwrap(),
            })
            .await
            .unwrap();
    }
    variant
}

fn sale(tenant: Uuid, user: Uuid, customer: Uuid, items: &[(Uuid, i64)]) -> ConfirmSale {
    ConfirmSale {
        actor: SaleActor {
            tenant,
            user,
            key: Uuid::new_v4(),
            request_id: Uuid::new_v4(),
        },
        id: Uuid::new_v4(),
        customer,
        live_session: None,
        cart: Cart::new(
            items
                .iter()
                .map(|(id, qty)| LineItem::new(*id, SaleQuantity::new(*qty).unwrap()).unwrap())
                .collect(),
        )
        .unwrap(),
    }
}

fn check_error<T>(result: Result<T, StoreError>, expected: StoreError) {
    assert_eq!(result.err(), Some(expected));
}

#[tokio::test(flavor = "current_thread")]
async fn two_sellers_cannot_sell_the_same_last_unit() {
    let shop = tenant().await;
    seller(shop);
    admin(&format!("INSERT INTO liveventas_private.memberships VALUES('{shop}','{}','SELLER','ACTIVE'); UPDATE liveventas_private.member_capacity SET active_members=3 WHERE tenant_id='{shop}';", user(2)));
    let mut a = connect().await;
    let mut b = connect().await;
    let buyer = customer(&mut a, shop).await;
    let item = variant(&mut a, shop, "ULTIMA", 1).await;
    let mut left = PgSales::new(&mut a);
    let mut right = PgSales::new(&mut b);
    let (a, b) = tokio::join!(
        left.confirm(sale(shop, user(3), buyer, &[(item, 1)])),
        right.confirm(sale(shop, user(2), buyer, &[(item, 1)]))
    );
    assert!(matches!(
        (&a, &b),
        (Ok(_), Err(StoreError::Conflict)) | (Err(StoreError::Conflict), Ok(_))
    ));
    assert_eq!(admin(&format!("SELECT on_hand,(SELECT count(*) FROM liveventas_private.stock_movements WHERE tenant_id='{shop}' AND order_id IS NOT NULL),(SELECT used FROM liveventas_private.order_usage WHERE tenant_id='{shop}') FROM liveventas_private.inventory WHERE tenant_id='{shop}';")).trim(),"0|1|1");
}

#[tokio::test(flavor = "current_thread")]
async fn same_intent_is_idempotent_with_price_snapshots_and_no_extra_quota() {
    let shop = tenant().await;
    let mut c = connect().await;
    let buyer = customer(&mut c, shop).await;
    let a = variant(&mut c, shop, "DOS", 6).await;
    let b = variant(&mut c, shop, "UNA", 6).await;
    let first = sale(shop, user(1), buyer, &[(a, 2), (b, 1)]);
    let mut retry = sale(shop, user(1), buyer, &[(b, 1), (a, 2)]);
    retry.actor.key = first.actor.key;
    let mut different = sale(shop, user(1), buyer, &[(a, 1), (b, 1)]);
    different.actor.key = first.actor.key;
    let stored = PgSales::new(&mut c).confirm(first).await.unwrap();
    assert_eq!(stored.order.total_minor, 14970);
    assert_eq!(stored.order.channel, "MANUAL");
    assert_eq!(stored.items.len(), 2);
    admin(&format!(
        "UPDATE liveventas_private.variants SET price_minor=6000 WHERE tenant_id='{shop}';"
    ));
    assert_eq!(PgSales::new(&mut c).confirm(retry).await.unwrap(), stored);
    check_error(
        PgSales::new(&mut c).confirm(different).await,
        StoreError::Conflict,
    );
    assert_eq!(
        PgSales::new(&mut c)
            .get(user(1), shop, stored.order.id)
            .await
            .unwrap(),
        stored
    );
    assert_eq!(
        admin(&format!(
            "SELECT used FROM liveventas_private.order_usage WHERE tenant_id='{shop}';"
        ))
        .trim(),
        "1"
    );
    let outside = tenant().await;
    check_error(
        PgSales::new(&mut c)
            .get(user(1), outside, stored.order.id)
            .await,
        StoreError::NotFound,
    );
}

#[tokio::test(flavor = "current_thread")]
async fn quota_race_is_monthly_and_rollbacks_leave_no_side_effects() {
    let shop = tenant().await;
    let mut a = connect().await;
    let mut b = connect().await;
    let buyer = customer(&mut a, shop).await;
    let item = variant(&mut a, shop, "CUPO", 6).await;
    admin(&format!("INSERT INTO liveventas_private.order_usage(tenant_id,month_start,used) VALUES ('{shop}',date_trunc('month',now() AT TIME ZONE 'America/Lima')::date,29), ('{shop}',(date_trunc('month',now() AT TIME ZONE 'America/Lima')-interval '1 month')::date,30);"));
    admin(&format!(
        "UPDATE liveventas_private.inventory SET reserved=6 WHERE tenant_id='{shop}';"
    ));
    check_error(
        PgSales::new(&mut a)
            .confirm(sale(shop, user(1), buyer, &[(item, 1)]))
            .await,
        StoreError::Conflict,
    );
    assert_eq!(
        admin(&format!(
            "SELECT min(used) FROM liveventas_private.order_usage WHERE tenant_id='{shop}';"
        ))
        .trim(),
        "29"
    );
    assert_eq!(
        admin(&format!(
            "SELECT count(*) FROM liveventas_private.orders WHERE tenant_id='{shop}';"
        ))
        .trim(),
        "0"
    );
    // El driver libera locks al procesar ROLLBACK. Darle un turno antes
    // de invocar el proceso síncrono que modifica la fixture.
    a.simple_query("SELECT 1").await.unwrap();
    admin(&format!(
        "UPDATE liveventas_private.inventory SET reserved=2 WHERE tenant_id='{shop}';"
    ));
    let mut left = PgSales::new(&mut a);
    let mut right = PgSales::new(&mut b);
    let (a, b) = tokio::join!(
        left.confirm(sale(shop, user(1), buyer, &[(item, 1)])),
        right.confirm(sale(shop, user(1), buyer, &[(item, 1)]))
    );
    assert!(matches!(
        (&a, &b),
        (Ok(_), Err(StoreError::Capacity)) | (Err(StoreError::Capacity), Ok(_))
    ));
    assert_eq!(
        admin(&format!(
            "SELECT on_hand,reserved FROM liveventas_private.inventory WHERE tenant_id='{shop}';"
        ))
        .trim(),
        "5|2"
    );
    assert_eq!(admin(&format!("SELECT array_agg(used ORDER BY month_start)::text FROM liveventas_private.order_usage WHERE tenant_id='{shop}';")).trim(),"{30,30}");
}

#[tokio::test(flavor = "current_thread")]
async fn live_channel_is_derived_and_closed_or_foreign_references_are_rejected() {
    let own = tenant().await;
    let foreign = tenant().await;
    let mut c = connect().await;
    let buyer = customer(&mut c, own).await;
    let outsider = customer(&mut c, foreign).await;
    let item = variant(&mut c, own, "LIVE", 4).await;
    let other_item = variant(&mut c, foreign, "AJENA", 3).await;
    let actor = || LiveActor {
        tenant: own,
        user: user(1),
        key: Uuid::new_v4(),
        request_id: Uuid::new_v4(),
    };
    let live = PgLive::new(&mut c)
        .start(StartLive {
            actor: actor(),
            id: Uuid::new_v4(),
            channel: LiveChannel::Instagram,
            label: LiveLabel::new("Sábado").unwrap(),
        })
        .await
        .unwrap();
    check_error(
        PgSales::new(&mut c)
            .confirm(sale(own, user(1), outsider, &[(item, 1)]))
            .await,
        StoreError::NotFound,
    );
    check_error(
        PgSales::new(&mut c)
            .confirm(sale(own, user(1), buyer, &[(other_item, 1)]))
            .await,
        StoreError::NotFound,
    );
    let mut command = sale(own, user(1), buyer, &[(item, 1)]);
    command.live_session = Some(live.id);
    let result = PgSales::new(&mut c).confirm(command).await.unwrap();
    assert_eq!(result.order.channel, "INSTAGRAM");
    PgLive::new(&mut c)
        .close(CloseLive {
            actor: actor(),
            id: live.id,
        })
        .await
        .unwrap();
    let mut command = sale(own, user(1), buyer, &[(item, 1)]);
    command.live_session = Some(live.id);
    check_error(
        PgSales::new(&mut c).confirm(command).await,
        StoreError::Conflict,
    );
    check_error(
        PgSales::new(&mut c)
            .list(
                user(4),
                own,
                OrderPage {
                    after: Uuid::nil(),
                    limit: 5,
                },
            )
            .await,
        StoreError::NotFound,
    );
}

#[tokio::test(flavor = "current_thread")]
async fn direct_seller_stock_write_and_context_from_committed_order_are_denied() {
    let shop = tenant().await;
    seller(shop);
    let mut c = connect().await;
    let buyer = customer(&mut c, shop).await;
    let item = variant(&mut c, shop, "RLS", 3).await;
    let order = PgSales::new(&mut c)
        .confirm(sale(shop, user(3), buyer, &[(item, 1)]))
        .await
        .unwrap();
    let tx = begin_identity(&mut c, user(3)).await.unwrap();
    let query=format!("UPDATE liveventas_private.inventory SET on_hand=0 WHERE tenant_id='{shop}' AND variant_id='{item}'");
    assert_eq!(tx.execute(&query, &[]).await.unwrap(), 0);
    tx.query_one(
        "SELECT set_config('liveventas.sale_order',$1,true)",
        &[&order.order.id.to_string()],
    )
    .await
    .unwrap();
    assert_eq!(tx.execute(&query, &[]).await.unwrap(), 0);
    code(
        tx.batch_execute("DELETE FROM liveventas_private.order_items")
            .await
            .unwrap_err(),
        "42501",
    );
    tx.rollback().await.unwrap();
    for table in ["orders", "order_items", "order_usage", "sale_requests"] {
        let query = format!("SELECT count(*) FROM liveventas_private.{table}");
        assert_eq!(c.query_one(&query, &[]).await.unwrap().get::<_, i64>(0), 0);
    }
}

#[tokio::test(flavor = "current_thread")]
async fn audit_failure_after_writing_stock_rolls_back_everything() {
    let shop = tenant().await;
    let mut c = connect().await;
    let buyer = customer(&mut c, shop).await;
    let a = variant(&mut c, shop, "A", 4).await;
    let b = variant(&mut c, shop, "B", 4).await;
    let first = sale(shop, user(1), buyer, &[(a, 1)]);
    let audit_id = first.actor.request_id;
    PgSales::new(&mut c).confirm(first).await.unwrap();
    let mut doomed = sale(shop, user(1), buyer, &[(a, 1), (b, 1)]);
    doomed.actor.request_id = audit_id;
    check_error(
        PgSales::new(&mut c).confirm(doomed).await,
        StoreError::Conflict,
    );
    let page = PgSales::new(&mut c)
        .list(
            user(1),
            shop,
            OrderPage {
                after: Uuid::nil(),
                limit: 10,
            },
        )
        .await
        .unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.quota.used, 1);
    assert_eq!(page.quota.max_orders, 30);
    assert_eq!(admin(&format!("SELECT (SELECT count(*) FROM liveventas_private.order_items WHERE tenant_id='{shop}'),(SELECT count(*) FROM liveventas_private.stock_movements WHERE tenant_id='{shop}' AND order_id IS NOT NULL),(SELECT count(*) FROM liveventas_private.sale_requests WHERE tenant_id='{shop}'),(SELECT sum(on_hand) FROM liveventas_private.inventory WHERE tenant_id='{shop}');")).trim(),"1|1|1|7");
}
