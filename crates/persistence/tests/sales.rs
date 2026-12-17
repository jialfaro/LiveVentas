mod support;

use liveventas_application::{
    catalog::{
        AdjustStock, CatalogActor, CatalogStore, CreateCustomer, CreateVariant, ProductTarget,
        VariantInput,
    },
    live::{CloseLive, LiveActor, LiveStore, StartLive},
    reports::{ExportPage, SalesReports},
    sales::{ConfirmSale, OrderPage, SaleActor, SalesStore},
    settlement::{ChangeFulfillment, RecordPayment, SettlementStore},
    StoreError,
};
use liveventas_domain::{
    catalog::{PriceMinor, ProductName, Sku, VariantLabel},
    customers::CustomerInput,
    inventory::AdjustmentReason,
    report_day::ReportDay,
    sales::{Cart, LineItem, LiveChannel, LiveLabel, SaleQuantity},
    settlement::{Fulfillment, ManualPayment, PaymentMethod},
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

fn operator(tenant: Uuid, user: Uuid) -> SaleActor {
    SaleActor {
        tenant,
        user,
        key: Uuid::new_v4(),
        request_id: Uuid::new_v4(),
    }
}

#[tokio::test(flavor = "current_thread")]
async fn daily_reports_use_lima_midnights_and_payment_dates() {
    let shop = tenant().await;
    seller(shop);
    let mut c = connect().await;
    let buyer = customer(&mut c, shop).await;
    let item = variant(&mut c, shop, "FECHA", 3).await;
    let mut store = PgSales::new(&mut c);
    let mut orders = Vec::new();
    for time in [
        "2026-12-02 04:59:59+00",
        "2026-12-02 05:00:00+00",
        "2026-12-03 05:00:00+00",
    ] {
        let id = store
            .confirm(sale(shop, user(1), buyer, &[(item, 1)]))
            .await
            .unwrap()
            .order
            .id;
        admin(&format!(
            "UPDATE liveventas_private.orders SET created_at='{time}' WHERE tenant_id='{shop}' AND id='{id}';"
        ));
        orders.push(id);
    }
    for (order, amount, time) in [
        (orders[0], 1000, "2026-12-02 05:00:00+00"),
        (orders[1], 2000, "2026-12-03 05:00:00+00"),
    ] {
        let receipt = store
            .record_payment(charge(operator(shop, user(3)), order, amount))
            .await
            .unwrap()
            .id;
        admin(&format!(
            "UPDATE liveventas_private.payment_entries SET created_at='{time}' WHERE tenant_id='{shop}' AND id='{receipt}';"
        ));
    }
    let day = ReportDay::parse("2026-12-02");
    let report = store.dashboard(user(3), shop, day).await.unwrap();
    assert_eq!(report.day, "2026-12-02");
    assert_eq!(report.confirmed_orders, 1);
    assert_eq!(report.sales_minor, 4990);
    assert_eq!(report.payment_entries, 1);
    assert_eq!(report.collected_minor, 1000);
    assert_eq!(report.pending_orders, 1);
    check_error(
        store.dashboard(user(2), shop, day).await,
        StoreError::NotFound,
    );
    let page = ExportPage {
        day,
        after: Uuid::nil(),
        limit: 2,
    };
    let exported = store.export_orders(user(1), shop, page).await.unwrap();
    assert_eq!(exported.day, report.day);
    assert_eq!(exported.items.len(), 1);
    assert_eq!(exported.items[0].id, orders[1]);
    assert_eq!(exported.items[0].paid_minor, 2000);
    let empty = store
        .export_orders(
            user(3),
            shop,
            ExportPage {
                day,
                after: orders[1],
                limit: 1,
            },
        )
        .await
        .unwrap();
    assert_eq!(empty.day, report.day);
    assert!(empty.items.is_empty());
    check_error(
        store
            .export_orders(
                user(2),
                shop,
                ExportPage {
                    day,
                    after: Uuid::nil(),
                    limit: 1,
                },
            )
            .await,
        StoreError::NotFound,
    );
}
fn charge(actor: SaleActor, order: Uuid, amount: i64) -> RecordPayment {
    RecordPayment {
        actor,
        order,
        id: Uuid::new_v4(),
        payment: ManualPayment::new(PaymentMethod::Yape, amount, Some("Referencia sintética"))
            .unwrap(),
    }
}
fn transition(actor: SaleActor, order: Uuid, to: Fulfillment) -> ChangeFulfillment {
    ChangeFulfillment {
        actor,
        order,
        id: Uuid::new_v4(),
        to,
    }
}

#[tokio::test(flavor = "current_thread")]
async fn receipts_are_idempotent_and_fulfillment_checks_live_balance() {
    use Fulfillment::{Delivered, Preparing, Shipped};
    let shop = tenant().await;
    seller(shop);
    let mut c = connect().await;
    let buyer = customer(&mut c, shop).await;
    let item = variant(&mut c, shop, "ENTREGA", 2).await;
    let creation = sale(shop, user(1), buyer, &[(item, 1)]);
    let mut creation_retry = sale(shop, user(1), buyer, &[(item, 1)]);
    creation_retry.actor.key = creation.actor.key;
    let mut store = PgSales::new(&mut c);
    let original = store.confirm(creation).await.unwrap();
    let order = original.order.id;
    let prepare = transition(operator(shop, user(3)), order, Preparing);
    check_error(
        store.change_fulfillment(prepare).await,
        StoreError::Conflict,
    );
    let payment = charge(operator(shop, user(3)), order, 1500);
    let receipt = store.record_payment(payment.clone()).await.unwrap();
    assert_eq!(receipt.balance_after_minor, 3490);
    check_error(
        store.change_fulfillment(prepare).await,
        StoreError::Conflict,
    );
    check_error(
        store
            .record_payment(charge(payment.actor, order, 1000))
            .await,
        StoreError::Conflict,
    );
    check_error(
        store
            .record_payment(charge(operator(shop, user(1)), order, 3491))
            .await,
        StoreError::Conflict,
    );
    let settled = store
        .record_payment(charge(operator(shop, user(1)), order, 3490))
        .await
        .unwrap();
    assert_eq!(settled.balance_after_minor, 0);
    assert_eq!(store.record_payment(payment).await.unwrap(), receipt);
    check_error(
        store
            .change_fulfillment(transition(operator(shop, user(1)), order, Shipped))
            .await,
        StoreError::Conflict,
    );
    let prepared = store.change_fulfillment(prepare).await.unwrap();
    assert_eq!(prepared.created_by, user(3));
    assert_eq!(store.change_fulfillment(prepare).await.unwrap(), prepared);
    check_error(
        store
            .change_fulfillment(transition(prepare.actor, order, Delivered))
            .await,
        StoreError::Conflict,
    );
    store
        .change_fulfillment(transition(operator(shop, user(1)), order, Shipped))
        .await
        .unwrap();
    store
        .change_fulfillment(transition(operator(shop, user(3)), order, Delivered))
        .await
        .unwrap();
    let hist = store
        .fulfillment_history(user(1), shop, order)
        .await
        .unwrap();
    assert_eq!(
        hist.iter()
            .map(|e| e.to_status.as_str())
            .collect::<Vec<_>>(),
        vec!["PREPARING", "SHIPPED", "DELIVERED"]
    );
    assert_eq!(
        store
            .get(user(1), shop, order)
            .await
            .unwrap()
            .order
            .net_paid_minor,
        4990
    );
    let page = store
        .list(
            user(1),
            shop,
            OrderPage {
                after: Uuid::nil(),
                limit: 1,
            },
        )
        .await
        .unwrap();
    assert_eq!(page.items[0].net_paid_minor, 4990);
    assert_eq!(page.items[0].fulfillment_status, "DELIVERED");
    assert_eq!(store.confirm(creation_retry).await.unwrap(), original);
    let receipts = store
        .list_payments(
            user(3),
            shop,
            order,
            OrderPage {
                after: Uuid::nil(),
                limit: 50,
            },
        )
        .await
        .unwrap();
    assert_eq!(receipts.len(), 2);
    assert_eq!(
        receipts.iter().map(|entry| entry.amount_minor).sum::<i64>(),
        4990
    );
}

#[tokio::test(flavor = "current_thread")]
async fn concurrent_payments_and_transitions_serialize_on_the_order() {
    let shop = tenant().await;
    seller(shop);
    let mut a = connect().await;
    let mut b = connect().await;
    let buyer = customer(&mut a, shop).await;
    let item = variant(&mut a, shop, "CARRERA", 2).await;
    let mut left = PgSales::new(&mut a);
    let mut right = PgSales::new(&mut b);
    let order = left
        .confirm(sale(shop, user(1), buyer, &[(item, 1)]))
        .await
        .unwrap()
        .order
        .id;
    let one = charge(operator(shop, user(1)), order, 4990);
    let two = charge(operator(shop, user(3)), order, 4990);
    let (a, b) = tokio::join!(left.record_payment(one), right.record_payment(two));
    assert!(matches!(
        (a, b),
        (Ok(_), Err(StoreError::Conflict)) | (Err(StoreError::Conflict), Ok(_))
    ));
    let one = transition(operator(shop, user(1)), order, Fulfillment::Preparing);
    let two = transition(operator(shop, user(3)), order, Fulfillment::Preparing);
    let (a, b) = tokio::join!(left.change_fulfillment(one), right.change_fulfillment(two));
    assert!(matches!(
        (a, b),
        (Ok(_), Err(StoreError::Conflict)) | (Err(StoreError::Conflict), Ok(_))
    ));
    let direct = transition(operator(shop, user(1)), order, Fulfillment::Delivered);
    let delivered = left.change_fulfillment(direct).await.unwrap();
    assert_eq!(delivered.from_status, "PREPARING");
    assert_eq!(
        left.fulfillment_history(user(3), shop, order)
            .await
            .unwrap()
            .len(),
        2
    );
}

#[tokio::test(flavor = "current_thread")]
async fn settlement_rolls_back_on_audit_failure_and_rejects_other_tenant_or_revoked_members() {
    let shop = tenant().await;
    let other = tenant().await;
    seller(shop);
    let mut c = connect().await;
    let buyer = customer(&mut c, shop).await;
    let item = variant(&mut c, shop, "COMPROBANTE", 1).await;
    let confirmation = sale(shop, user(1), buyer, &[(item, 1)]);
    let audit = confirmation.actor.request_id;
    let mut store = PgSales::new(&mut c);
    let order = store.confirm(confirmation).await.unwrap().order.id;
    let mut has_collision = charge(operator(shop, user(3)), order, 4990);
    has_collision.actor.request_id = audit;
    check_error(
        store.record_payment(has_collision.clone()).await,
        StoreError::Conflict,
    );
    let recorded = store.get(user(1), shop, order).await.unwrap();
    assert_eq!(recorded.order.net_paid_minor, 0);
    has_collision.actor.request_id = Uuid::new_v4();
    let paid = store.record_payment(has_collision.clone()).await.unwrap();
    assert_eq!(paid.balance_after_minor, 0);
    let mut next = transition(operator(shop, user(1)), order, Fulfillment::Preparing);
    next.actor.request_id = audit;
    check_error(store.change_fulfillment(next).await, StoreError::Conflict);
    assert!(store
        .fulfillment_history(user(1), shop, order)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        store
            .get(user(1), shop, order)
            .await
            .unwrap()
            .order
            .fulfillment_status,
        "PENDING"
    );
    check_error(
        store
            .record_payment(charge(operator(other, user(1)), order, 1))
            .await,
        StoreError::NotFound,
    );
    check_error(
        store.fulfillment_history(user(2), shop, order).await,
        StoreError::NotFound,
    );
    check_error(
        store
            .change_fulfillment(transition(
                operator(shop, user(4)),
                order,
                Fulfillment::Preparing,
            ))
            .await,
        StoreError::NotFound,
    );
    // Ejecutar la consulta síncrona tras procesar ROLLBACK en el mismo driver.
    c.simple_query("SELECT 1").await.unwrap();
    admin(&format!("UPDATE liveventas_private.memberships SET status='INACTIVE' WHERE tenant_id='{shop}' AND user_id='{}';",user(3)));
    check_error(
        PgSales::new(&mut c).record_payment(has_collision).await,
        StoreError::NotFound,
    );
    let tx = begin_identity(&mut c, user(1)).await.unwrap();
    let update = format!(
        "UPDATE liveventas_private.orders SET fulfillment_status='DELIVERED' WHERE id='{order}'"
    );
    assert_eq!(tx.execute(&update, &[]).await.unwrap(), 0);
    code(
        tx.batch_execute("DELETE FROM liveventas_private.payment_entries")
            .await
            .unwrap_err(),
        "42501",
    );
    tx.rollback().await.unwrap();
    for table in [
        "payment_entries",
        "order_status_history",
        "order_operation_requests",
    ] {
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
}
