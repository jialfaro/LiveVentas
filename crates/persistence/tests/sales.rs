mod support;

use liveventas_application::{
    catalog::{
        AdjustStock, CatalogActor, CatalogPage, CatalogStore, CreateCustomer, CreateVariant,
        ProductTarget, SetVariantPrice, VariantInput, VariantSearch,
    },
    live::{CloseLive, LiveActor, LiveStore, StartLive},
    reports::{ExportPage, SalesReports},
    reservations::{ReservationOrder, ReservationSettingsStore, ReservationStore},
    sales::{ConfirmSale, OrderPage, SaleActor, SalesStore},
    settlement::{ChangeFulfillment, RecordPayment, SettlementStore},
    AddSeller, StoreError, TenancyStore,
};
use liveventas_domain::{
    catalog::{PriceMinor, ProductName, Sku, VariantLabel},
    customers::CustomerInput,
    inventory::AdjustmentReason,
    report_day::ReportDay,
    reservations::{PaymentIntent, ReservationTtl},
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
    let order = match (a, b) {
        (Ok(order), Err(StoreError::Capacity)) | (Err(StoreError::Capacity), Ok(order)) => order,
        _ => panic!("Solo una venta puede consumir el último cupo"),
    };
    assert_eq!(
        admin(&format!(
            "SELECT on_hand,reserved FROM liveventas_private.inventory WHERE tenant_id='{shop}';"
        ))
        .trim(),
        "5|2"
    );
    assert_eq!(admin(&format!("SELECT array_agg(used ORDER BY month_start)::text FROM liveventas_private.order_usage WHERE tenant_id='{shop}';")).trim(),"{30,30}");
    let order_id = order.order.id;
    assert_eq!(
        admin(&format!(
            "SELECT count(*) FROM liveventas_private.orders o
         JOIN liveventas_private.order_usage u ON u.tenant_id=o.tenant_id
           AND u.month_start=liveventas_private.lima_month_start(o.created_at)
         WHERE o.tenant_id='{shop}' AND o.id='{order_id}' AND u.used=30;"
        ))
        .trim(),
        "1"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn order_month_switches_at_lima_midnight_even_across_utc_year_rollover() {
    let mut client = connect().await;
    let tx = begin_identity(&mut client, user(1)).await.unwrap();
    for (instant, expected) in [
        ("2026-12-31T23:59:59Z", "2026-12-01"),
        ("2027-01-01T04:59:59.999999Z", "2026-12-01"),
        ("2027-01-01T05:00:00Z", "2027-01-01"),
        ("2027-02-01T04:59:59Z", "2027-01-01"),
        ("2027-02-01T05:00:00Z", "2027-02-01"),
    ] {
        let month: String = tx
            .query_one(
                "SELECT liveventas_private.lima_month_start($1::text::timestamptz)::text",
                &[&instant],
            )
            .await
            .unwrap()
            .get(0);
        assert_eq!(month, expected, "{instant}");
    }
    tx.rollback().await.unwrap();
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

fn reservation_stock(shop: Uuid, item: Uuid) -> String {
    admin(&format!(
        "SELECT on_hand,reserved FROM liveventas_private.inventory WHERE tenant_id='{shop}' AND variant_id='{item}';"
    )).trim().to_owned()
}

fn past_deadline(shop: Uuid, order: Uuid) {
    admin(&format!(
        "UPDATE liveventas_private.orders SET created_at=clock_timestamp()-interval '2 days',
          expires_at=clock_timestamp()-interval '1 day' WHERE tenant_id='{shop}' AND id='{order}';"
    ));
}

#[tokio::test(flavor = "current_thread")]
async fn hold_freezes_price_and_deadline_and_shares_checkout_quota_and_key() {
    let shop = tenant().await;
    seller(shop);
    let mut c = connect().await;
    let buyer = customer(&mut c, shop).await;
    let item = variant(&mut c, shop, "RESERVAR", 5).await;
    let request = sale(shop, user(3), buyer, &[(item, 2)]);
    let actor = request.actor;
    let mut sales = PgSales::new(&mut c);
    let held = sales.hold(request).await.unwrap();
    let id = held.detail.order.id;
    assert_eq!(held.detail.order.commercial_status, "HELD");
    assert_eq!(held.detail.order.total_minor, 9980);
    assert_eq!(held.detail.items[0].unit_price_minor, 4990);
    assert_eq!(reservation_stock(shop, item), "5|2");
    assert_eq!(admin(&format!("SELECT count(*) FROM liveventas_private.orders WHERE tenant_id='{shop}' AND id='{id}' AND expires_at>=created_at+interval '24 hours' AND expires_at<=clock_timestamp()+interval '24 hours';")).trim(), "1");
    PgCatalog::new(&mut c)
        .set_price(SetVariantPrice {
            actor: catalog_actor(shop),
            variant: item,
            price: PriceMinor::new(9000).unwrap(),
        })
        .await
        .unwrap();
    let mut sales = PgSales::new(&mut c);
    sales
        .set_reservation_ttl(operator(shop, user(1)), ReservationTtl::new(60).unwrap())
        .await
        .unwrap();
    let mut retry = sale(shop, user(3), buyer, &[(item, 2)]);
    retry.actor.key = actor.key;
    assert_eq!(sales.hold(retry).await.unwrap(), held);
    let mut mislabeled = sale(shop, user(3), buyer, &[(item, 2)]);
    mislabeled.actor.key = actor.key;
    check_error(sales.confirm(mislabeled).await, StoreError::Conflict);
    check_error(
        sales
            .confirm(sale(shop, user(1), buyer, &[(item, 4)]))
            .await,
        StoreError::Conflict,
    );
    check_error(sales.get(user(1), shop, id).await, StoreError::NotFound);
    let listing = sales
        .list(
            user(1),
            shop,
            OrderPage {
                after: Uuid::nil(),
                limit: 20,
            },
        )
        .await
        .unwrap();
    assert!(listing.items.is_empty());
    assert_eq!(listing.quota.used, 1);
    assert_eq!(
        sales
            .dashboard(user(1), shop, None)
            .await
            .unwrap()
            .confirmed_orders,
        0
    );
    let exported = sales
        .export_orders(
            user(1),
            shop,
            ExportPage {
                day: None,
                after: Uuid::nil(),
                limit: 20,
            },
        )
        .await
        .unwrap();
    assert!(exported.items.is_empty());
    assert_eq!(
        sales.get_reservation(user(3), shop, id).await.unwrap(),
        held
    );
    assert_eq!(reservation_stock(shop, item), "5|2");
    let later = sales
        .hold(sale(shop, user(3), buyer, &[(item, 1)]))
        .await
        .unwrap();
    let later_id = later.detail.order.id;
    assert_eq!(later.detail.order.total_minor, 9000);
    assert_eq!(admin(&format!("SELECT count(*) FROM liveventas_private.orders WHERE tenant_id='{shop}' AND id='{later_id}' AND expires_at>=created_at+interval '1 hour' AND expires_at<=clock_timestamp()+interval '1 hour';")).trim(), "1");
    let tx = begin_identity(&mut c, user(3)).await.unwrap();
    tx.query_one(
        "SELECT set_config('liveventas.expiring_order',$1,true)",
        &[&id.to_string()],
    )
    .await
    .unwrap();
    code(tx.execute(&format!("INSERT INTO liveventas_private.reservation_status_history(tenant_id,order_id,from_status,to_status,actor_id,request_id) VALUES('{shop}','{id}','HELD','EXPIRED','{}','{}')", user(3), Uuid::new_v4()),&[]).await.unwrap_err(),"42501");
    tx.rollback().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn sale_and_hold_compete_for_one_unit_and_use_quota_once() {
    let shop = tenant().await;
    seller(shop);
    let mut a = connect().await;
    let mut b = connect().await;
    let buyer = customer(&mut a, shop).await;
    let item = variant(&mut a, shop, "RESERVA-CARRERA", 1).await;
    let mut left = PgSales::new(&mut a);
    let mut right = PgSales::new(&mut b);
    let (sale, hold) = tokio::join!(
        left.confirm(sale(shop, user(1), buyer, &[(item, 1)])),
        right.hold(sale(shop, user(3), buyer, &[(item, 1)]))
    );
    assert_eq!(sale.is_ok() as u8 + hold.is_ok() as u8, 1);
    if sale.is_ok() {
        check_error(hold, StoreError::Conflict);
        assert_eq!(reservation_stock(shop, item), "0|0");
    } else {
        check_error(sale, StoreError::Conflict);
        assert_eq!(reservation_stock(shop, item), "1|1");
    }
    assert_eq!(admin(&format!("SELECT (SELECT used FROM liveventas_private.order_usage WHERE tenant_id='{shop}'), (SELECT count(*) FROM liveventas_private.orders WHERE tenant_id='{shop}'), (SELECT count(*) FROM liveventas_private.stock_movements WHERE tenant_id='{shop}' AND order_id IS NOT NULL);")).trim(),"1|1|1");
}

#[tokio::test(flavor = "current_thread")]
async fn two_stock_operations_expire_one_reservation_exactly_once() {
    let shop = tenant().await;
    seller(shop);
    let mut a = connect().await;
    let mut b = connect().await;
    let buyer = customer(&mut a, shop).await;
    let item = variant(&mut a, shop, "LIBERAR", 2).await;
    let second = variant(&mut a, shop, "MISMA-RESERVA", 1).await;
    let mut left = PgSales::new(&mut a);
    let mut right = PgSales::new(&mut b);
    let request = sale(shop, user(1), buyer, &[(item, 2), (second, 1)]);
    let actor = request.actor;
    let held = left.hold(request).await.unwrap();
    let id = held.detail.order.id;
    past_deadline(shop, id);
    let (a, b) = tokio::join!(
        left.confirm(sale(shop, user(1), buyer, &[(item, 2)])),
        right.hold(sale(shop, user(3), buyer, &[(item, 2)]))
    );
    assert_eq!(a.is_ok() as u8 + b.is_ok() as u8, 1);
    let expired = left.get_reservation(user(1), shop, id).await.unwrap();
    assert_eq!(expired.detail.order.commercial_status, "EXPIRED");
    assert_eq!(reservation_stock(shop, second), "1|0");
    assert_eq!(admin(&format!("SELECT (SELECT count(*) FROM liveventas_private.reservation_status_history WHERE tenant_id='{shop}' AND order_id='{id}' AND to_status='EXPIRED'),(SELECT count(*) FROM liveventas_private.stock_movements WHERE tenant_id='{shop}' AND order_id='{id}' AND delta_reserved<0),(SELECT used FROM liveventas_private.order_usage WHERE tenant_id='{shop}');")).trim(), "1|2|2");
    let mut retry = sale(shop, user(1), buyer, &[(second, 1), (item, 2)]);
    retry.actor.key = actor.key;
    let replayed = left.hold(retry).await.unwrap();
    assert_eq!(replayed.detail.order.id, id);
    assert_eq!(replayed.detail.order.commercial_status, "HELD");
}

#[tokio::test(flavor = "current_thread")]
async fn expiry_survives_stock_conflict_and_owner_adjustment_sees_released_stock() {
    let shop = tenant().await;
    let mut c = connect().await;
    let buyer = customer(&mut c, shop).await;
    let item = variant(&mut c, shop, "EXPIRAR", 4).await;
    let held = PgSales::new(&mut c)
        .hold(sale(shop, user(1), buyer, &[(item, 4)]))
        .await
        .unwrap();
    let id = held.detail.order.id;
    past_deadline(shop, id);
    check_error(
        PgSales::new(&mut c)
            .confirm(sale(shop, user(1), buyer, &[(item, 5)]))
            .await,
        StoreError::Conflict,
    );
    assert_eq!(reservation_stock(shop, item), "4|0");
    assert_eq!(admin(&format!("SELECT commercial_status FROM liveventas_private.orders WHERE id='{id}' AND tenant_id='{shop}';")).trim(),"EXPIRED");
    let held = PgSales::new(&mut c)
        .hold(sale(shop, user(1), buyer, &[(item, 4)]))
        .await
        .unwrap();
    past_deadline(shop, held.detail.order.id);
    let page = PgCatalog::new(&mut c)
        .list_variants(
            user(1),
            shop,
            VariantSearch {
                query: "EXPIRAR".into(),
                active: true,
                page: CatalogPage {
                    after: Uuid::nil(),
                    limit: 10,
                },
            },
        )
        .await
        .unwrap();
    assert_eq!(page.items[0].balance.available(), 4);
    let held = PgSales::new(&mut c)
        .hold(sale(shop, user(1), buyer, &[(item, 4)]))
        .await
        .unwrap();
    past_deadline(shop, held.detail.order.id);
    let movement = PgCatalog::new(&mut c)
        .adjust_stock(AdjustStock {
            actor: catalog_actor(shop),
            id: Uuid::new_v4(),
            variant: item,
            delta: -4,
            reason: AdjustmentReason::new("Retiro sintético").unwrap(),
        })
        .await
        .unwrap();
    assert_eq!(movement.balance.on_hand(), 0);
    assert_eq!(reservation_stock(shop, item), "0|0");
}

#[tokio::test(flavor = "current_thread")]
async fn hold_rolls_back_and_expiry_with_money_keeps_stock_private() {
    let shop = tenant().await;
    let another = tenant().await;
    seller(shop);
    let mut c = connect().await;
    let buyer = customer(&mut c, shop).await;
    let other_buyer = customer(&mut c, another).await;
    let item = variant(&mut c, shop, "RETENCION", 2).await;
    let request = sale(shop, user(1), buyer, &[(item, 1)]);
    let id = request.id;
    let conflict = request.actor.request_id;
    admin(&format!("INSERT INTO liveventas_private.audit_events(id,tenant_id,actor_id,event_type,request_id) VALUES('{conflict}','{shop}','{}','TEST_HOLD','{conflict}');",user(1)));
    let mut sales = PgSales::new(&mut c);
    check_error(
        sales
            .hold(sale(another, user(1), other_buyer, &[(item, 1)]))
            .await,
        StoreError::NotFound,
    );
    let mut retry = sale(shop, user(1), buyer, &[(item, 1)]);
    retry.id = id;
    retry.actor.key = request.actor.key;
    check_error(sales.hold(request).await, StoreError::Conflict);
    assert_eq!(reservation_stock(shop, item), "2|0");
    assert_eq!(
        admin(&format!(
            "SELECT count(*) FROM liveventas_private.orders WHERE id='{id}';"
        ))
        .trim(),
        "0"
    );
    let held = sales.hold(retry).await.unwrap();
    let reserve = held.detail.order.id;
    sales
        .record_reservation_payment(
            charge(operator(shop, user(1)), reserve, 1000),
            PaymentIntent::Regular,
        )
        .await
        .unwrap();
    past_deadline(shop, reserve);
    check_error(
        sales.get_reservation(user(2), shop, reserve).await,
        StoreError::NotFound,
    );
    check_error(
        sales.get_reservation(user(1), another, reserve).await,
        StoreError::NotFound,
    );
    let result = sales.get_reservation(user(3), shop, reserve).await.unwrap();
    assert_eq!(result.detail.order.commercial_status, "REVIEW_REQUIRED");
    assert_eq!(result.detail.order.net_paid_minor, 1000);
    assert_eq!(reservation_stock(shop, item), "2|1");
    let tx = begin_identity(&mut c, user(1)).await.unwrap();
    code(tx.execute(&format!("UPDATE liveventas_private.inventory SET reserved=0 WHERE tenant_id='{shop}' AND variant_id='{item}'"),&[]).await.unwrap_err(),"42501");
    tx.rollback().await.unwrap();
    assert_eq!(reservation_stock(shop, item), "2|1");
    let tx = begin_identity(&mut c, user(1)).await.unwrap();
    let old: String = tx.query_one(
        "SELECT id::text FROM liveventas_private.stock_movements WHERE order_id=$1::text::uuid AND movement_kind='HOLD'",
        &[&reserve.to_string()],
    ).await.unwrap().get(0);
    tx.query_one(
        "SELECT set_config('liveventas.stock_movement',$1,true)",
        &[&old],
    )
    .await
    .unwrap();
    assert_eq!(tx.execute(
        &format!("UPDATE liveventas_private.inventory SET reserved=0 WHERE tenant_id='{shop}' AND variant_id='{item}'"),
        &[],
    ).await.unwrap(),0);
    tx.rollback().await.unwrap();
    assert_eq!(reservation_stock(shop, item), "2|1");
}

#[tokio::test(flavor = "current_thread")]
async fn sale_and_reservation_share_the_last_free_slot_across_distinct_stock() {
    let shop = tenant().await;
    let mut a = connect().await;
    let mut b = connect().await;
    let buyer = customer(&mut a, shop).await;
    let first = variant(&mut a, shop, "CUPO-VENTA", 1).await;
    let second = variant(&mut a, shop, "CUPO-RESERVA", 1).await;
    admin(&format!("INSERT INTO liveventas_private.order_usage(tenant_id,month_start,used) VALUES('{shop}',date_trunc('month',now() AT TIME ZONE 'America/Lima')::date,29);"));
    let mut left = PgSales::new(&mut a);
    let mut right = PgSales::new(&mut b);
    let (sale, hold) = tokio::join!(
        left.confirm(sale(shop, user(1), buyer, &[(first, 1)])),
        right.hold(sale(shop, user(1), buyer, &[(second, 1)]))
    );
    if sale.is_ok() {
        check_error(hold, StoreError::Capacity);
        assert_eq!(reservation_stock(shop, first), "0|0");
        assert_eq!(reservation_stock(shop, second), "1|0");
    } else {
        check_error(sale, StoreError::Capacity);
        assert!(hold.is_ok());
        assert_eq!(reservation_stock(shop, first), "1|0");
        assert_eq!(reservation_stock(shop, second), "1|1");
    }
    assert_eq!(admin(&format!("SELECT used,(SELECT count(*) FROM liveventas_private.orders WHERE tenant_id='{shop}') FROM liveventas_private.order_usage WHERE tenant_id='{shop}';")).trim(),"30|1");
}

fn reservation_path(shop: Uuid, actor: Uuid, order: Uuid) -> ReservationOrder {
    ReservationOrder {
        actor: operator(shop, actor),
        order,
    }
}

fn cancel_reason() -> AdjustmentReason {
    AdjustmentReason::new("Cancelación sintética del cliente").unwrap()
}

#[tokio::test(flavor = "current_thread")]
async fn partial_and_final_deposits_confirm_the_same_reservation_once() {
    let shop = tenant().await;
    seller(shop);
    let mut a = connect().await;
    let mut b = connect().await;
    let buyer = customer(&mut a, shop).await;
    let item = variant(&mut a, shop, "CONFIRMAR-RESERVA", 5).await;
    admin(&format!("UPDATE liveventas_private.variants SET price_minor=4000 WHERE tenant_id='{shop}' AND id='{item}';"));
    let mut left = PgSales::new(&mut a);
    let mut right = PgSales::new(&mut b);
    let held = left
        .hold(sale(shop, user(3), buyer, &[(item, 2)]))
        .await
        .unwrap();
    let id = held.detail.order.id;
    admin(&format!("UPDATE liveventas_private.orders SET created_at=clock_timestamp()-interval '2 days' WHERE id='{id}' AND tenant_id='{shop}';"));
    let partial = charge(operator(shop, user(3)), id, 2000);
    let receipt = left
        .record_reservation_payment(partial.clone(), PaymentIntent::Regular)
        .await
        .unwrap();
    assert_eq!(
        (receipt.paid_after_minor, receipt.balance_after_minor),
        (2000, 6000)
    );
    check_error(
        left.confirm_reservation(reservation_path(shop, user(3), id))
            .await,
        StoreError::Conflict,
    );
    check_error(
        left.record_reservation_payment(
            charge(operator(shop, user(3)), id, 6001),
            PaymentIntent::Regular,
        )
        .await,
        StoreError::Conflict,
    );
    let closing = charge(operator(shop, user(1)), id, 6000);
    let receipt2 = left
        .record_reservation_payment(closing, PaymentIntent::Regular)
        .await
        .unwrap();
    assert_eq!(
        (receipt2.paid_after_minor, receipt2.balance_after_minor),
        (8000, 0)
    );
    assert_eq!(reservation_stock(shop, item), "5|2");
    let left_command = reservation_path(shop, user(3), id);
    let right_command = reservation_path(shop, user(1), id);
    let (x, y) = tokio::join!(
        left.confirm_reservation(left_command),
        right.confirm_reservation(right_command)
    );
    let (confirmed, key) = match (x, y) {
        (Ok(value), Err(StoreError::Conflict)) => (value, left_command),
        (Err(StoreError::Conflict), Ok(value)) => (value, right_command),
        results => panic!("Se esperaba una confirmación y un conflicto: {results:?}"),
    };
    assert_eq!(left.confirm_reservation(key).await.unwrap(), confirmed);
    assert_eq!(confirmed.detail.order.id, id);
    assert_eq!(confirmed.detail.order.net_paid_minor, 8000);
    assert_eq!(confirmed.detail.order.commercial_status, "CONFIRMED");
    assert!(confirmed.confirmed_at.is_some());
    let report = left.dashboard(user(1), shop, None).await.unwrap();
    assert_eq!((report.confirmed_orders, report.sales_minor), (1, 8000));
    let export = left
        .export_orders(
            user(1),
            shop,
            ExportPage {
                day: None,
                after: Uuid::nil(),
                limit: 20,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        export.items[0].created_at,
        confirmed.confirmed_at.as_deref().unwrap()
    );
    assert_eq!(reservation_stock(shop, item), "3|0");
    left.change_fulfillment(transition(
        operator(shop, user(3)),
        id,
        Fulfillment::Preparing,
    ))
    .await
    .unwrap();
    assert_eq!(left.confirm_reservation(key).await.unwrap(), confirmed);
    assert_eq!(
        left.record_reservation_payment(partial, PaymentIntent::Regular)
            .await
            .unwrap(),
        receipt
    );
    assert_eq!(admin(&format!("SELECT used,(SELECT count(*) FROM liveventas_private.stock_movements WHERE order_id='{id}' AND movement_kind='CONSUME') FROM liveventas_private.order_usage WHERE tenant_id='{shop}';")).trim(),"1|1");
}

#[tokio::test(flavor = "current_thread")]
async fn expiration_wins_against_late_payment_and_review_requires_explicit_owner_action() {
    let shop = tenant().await;
    seller(shop);
    let mut a = connect().await;
    let mut b = connect().await;
    let buyer = customer(&mut a, shop).await;
    let item = variant(&mut a, shop, "ABONO-TARDIO", 2).await;
    let mut left = PgSales::new(&mut a);
    let mut right = PgSales::new(&mut b);
    let held = left
        .hold(sale(shop, user(3), buyer, &[(item, 1)]))
        .await
        .unwrap()
        .detail
        .order
        .id;
    past_deadline(shop, held);
    let (payment, read) = tokio::join!(
        left.record_reservation_payment(
            charge(operator(shop, user(3)), held, 1000),
            PaymentIntent::Regular
        ),
        right.get_reservation(user(1), shop, held)
    );
    check_error(payment, StoreError::ReservationPaymentExpired);
    assert_eq!(read.unwrap().detail.order.commercial_status, "EXPIRED");
    assert_eq!(reservation_stock(shop, item), "2|0");
    assert_eq!(
        admin(&format!(
            "SELECT count(*) FROM liveventas_private.payment_entries WHERE order_id='{held}';"
        ))
        .trim(),
        "0"
    );

    let review = left
        .hold(sale(shop, user(3), buyer, &[(item, 1)]))
        .await
        .unwrap()
        .detail
        .order
        .id;
    left.record_reservation_payment(
        charge(operator(shop, user(3)), review, 1000),
        PaymentIntent::Regular,
    )
    .await
    .unwrap();
    past_deadline(shop, review);
    check_error(
        left.record_reservation_payment(
            charge(operator(shop, user(3)), review, 3990),
            PaymentIntent::Regular,
        )
        .await,
        StoreError::Conflict,
    );
    check_error(
        left.record_reservation_payment(
            charge(operator(shop, user(3)), review, 3990),
            PaymentIntent::ResolveReview,
        )
        .await,
        StoreError::Forbidden,
    );
    let result = left.get_reservation(user(1), shop, review).await.unwrap();
    assert_eq!(result.detail.order.commercial_status, "REVIEW_REQUIRED");
    assert_eq!(result.detail.order.net_paid_minor, 1000);
    assert_eq!(reservation_stock(shop, item), "2|1");
    left.record_reservation_payment(
        charge(operator(shop, user(1)), review, 3990),
        PaymentIntent::ResolveReview,
    )
    .await
    .unwrap();
    check_error(
        left.confirm_reservation(reservation_path(shop, user(3), review))
            .await,
        StoreError::Forbidden,
    );
    left.confirm_reservation(reservation_path(shop, user(1), review))
        .await
        .unwrap();
    assert_eq!(reservation_stock(shop, item), "1|0");
}

#[tokio::test(flavor = "current_thread")]
async fn owner_refunds_serialize_and_cancellation_replays_original_state() {
    let shop = tenant().await;
    let other = tenant().await;
    seller(shop);
    let mut a = connect().await;
    let mut b = connect().await;
    let buyer = customer(&mut a, shop).await;
    let item = variant(&mut a, shop, "DEVOLUCION", 2).await;
    let mut left = PgSales::new(&mut a);
    let mut right = PgSales::new(&mut b);
    let id = left
        .hold(sale(shop, user(3), buyer, &[(item, 1)]))
        .await
        .unwrap()
        .detail
        .order
        .id;
    let deposit = charge(operator(shop, user(3)), id, 4000);
    let original = left
        .record_reservation_payment(deposit.clone(), PaymentIntent::Regular)
        .await
        .unwrap();
    check_error(
        left.cancel_reservation(reservation_path(shop, user(3), id), cancel_reason())
            .await,
        StoreError::Forbidden,
    );
    let review = reservation_path(shop, user(1), id);
    let snapshot = left
        .cancel_reservation(review, cancel_reason())
        .await
        .unwrap();
    assert_eq!(snapshot.detail.order.commercial_status, "REVIEW_REQUIRED");
    check_error(
        left.record_refund(charge(operator(other, user(1)), id, 3000))
            .await,
        StoreError::NotFound,
    );
    check_error(
        left.record_refund(charge(operator(shop, user(3)), id, 3000))
            .await,
        StoreError::Forbidden,
    );
    let refund = charge(operator(shop, user(1)), id, 3000);
    let (x, y) = tokio::join!(
        left.record_refund(refund.clone()),
        right.record_refund(charge(operator(shop, user(1)), id, 3000))
    );
    assert!(matches!(
        (x, y),
        (Ok(_), Err(StoreError::Conflict)) | (Err(StoreError::Conflict), Ok(_))
    ));
    let retained = left.get_reservation(user(1), shop, id).await.unwrap();
    assert_eq!(retained.detail.order.net_paid_minor, 1000);
    assert_eq!(reservation_stock(shop, item), "2|1");
    check_error(
        left.cancel_reservation(reservation_path(shop, user(1), id), cancel_reason())
            .await,
        StoreError::Conflict,
    );
    let last = charge(operator(shop, user(1)), id, 1000);
    let refund_receipt = left.record_refund(last.clone()).await.unwrap();
    assert_eq!(
        (
            refund_receipt.paid_after_minor,
            refund_receipt.balance_after_minor
        ),
        (0, 4990)
    );
    let renewed = left
        .record_reservation_payment(
            charge(operator(shop, user(1)), id, 500),
            PaymentIntent::ResolveReview,
        )
        .await
        .unwrap();
    assert_eq!(renewed.paid_after_minor, 500);
    left.record_refund(charge(operator(shop, user(1)), id, 500))
        .await
        .unwrap();
    left.cancel_reservation(reservation_path(shop, user(1), id), cancel_reason())
        .await
        .unwrap();
    assert_eq!(reservation_stock(shop, item), "2|0");
    assert_eq!(left.record_refund(last).await.unwrap(), refund_receipt);
    assert_eq!(
        left.cancel_reservation(review, cancel_reason())
            .await
            .unwrap(),
        snapshot
    );
    assert_eq!(
        left.record_reservation_payment(deposit, PaymentIntent::Regular)
            .await
            .unwrap(),
        original
    );
    let report = left.dashboard(user(1), shop, None).await.unwrap();
    assert_eq!((report.payment_entries, report.collected_minor), (2, 4500));
    let edited_reason = AdjustmentReason::new("Motivo cambiado").unwrap();
    check_error(
        left.cancel_reservation(review, edited_reason).await,
        StoreError::Conflict,
    );
}

#[tokio::test(flavor = "current_thread")]
async fn confirmation_rolls_back_when_audit_fails_and_unpaid_seller_can_cancel() {
    let shop = tenant().await;
    seller(shop);
    let mut c = connect().await;
    let buyer = customer(&mut c, shop).await;
    let item = variant(&mut c, shop, "RESOLVER", 2).await;
    let mut store = PgSales::new(&mut c);
    let order = store
        .hold(sale(shop, user(3), buyer, &[(item, 1)]))
        .await
        .unwrap()
        .detail
        .order
        .id;
    let deposit = charge(operator(shop, user(3)), order, 4990);
    let audit = deposit.actor.request_id;
    store
        .record_reservation_payment(deposit, PaymentIntent::Regular)
        .await
        .unwrap();
    let mut confirmation = reservation_path(shop, user(3), order);
    confirmation.actor.request_id = audit;
    check_error(
        store.confirm_reservation(confirmation).await,
        StoreError::Conflict,
    );
    assert_eq!(reservation_stock(shop, item), "2|1");
    assert_eq!(
        store
            .get_reservation(user(3), shop, order)
            .await
            .unwrap()
            .detail
            .order
            .commercial_status,
        "HELD"
    );
    confirmation.actor.request_id = Uuid::new_v4();
    store.confirm_reservation(confirmation).await.unwrap();
    let next = store
        .hold(sale(shop, user(3), buyer, &[(item, 1)]))
        .await
        .unwrap()
        .detail
        .order
        .id;
    let cancelled = store
        .cancel_reservation(reservation_path(shop, user(3), next), cancel_reason())
        .await
        .unwrap();
    assert_eq!(cancelled.detail.order.commercial_status, "CANCELLED");
    assert_eq!(reservation_stock(shop, item), "1|0");
}

#[tokio::test(flavor = "current_thread")]
async fn database_policies_reject_seller_refund_and_unpaid_confirmation() {
    let shop = tenant().await;
    seller(shop);
    let mut c = connect().await;
    let buyer = customer(&mut c, shop).await;
    let item = variant(&mut c, shop, "POLICY-RESOLVER", 1).await;
    let mut store = PgSales::new(&mut c);
    let id = store
        .hold(sale(shop, user(3), buyer, &[(item, 1)]))
        .await
        .unwrap()
        .detail
        .order
        .id;
    let receipt = store
        .record_reservation_payment(
            charge(operator(shop, user(3)), id, 2000),
            PaymentIntent::Regular,
        )
        .await
        .unwrap();

    for (role, operation, statement) in [
        (user(1),"CONFIRM_RESERVATION",format!("INSERT INTO liveventas_private.reservation_status_history
           (tenant_id,order_id,from_status,to_status,actor_id,request_id,net_paid_minor)
           VALUES('{shop}','{id}','HELD','CONFIRMED','{}','{}',2000)",user(1),Uuid::new_v4())),
        (user(3),"RECORD_REFUND",format!("INSERT INTO liveventas_private.payment_entries
           (id,tenant_id,order_id,kind,method,amount_minor,previous_id,paid_after_minor,balance_after_minor,created_by,entry_number)
           VALUES('{}','{shop}','{id}','REFUND','YAPE',1000,'{}',1000,3990,'{}',2)",Uuid::new_v4(),receipt.id,user(3))),
    ] {
        let tx=begin_identity(&mut c,role).await.unwrap();
        tx.query_one(
            "SELECT set_config('liveventas.expiring_order',$1,true),
                    set_config('liveventas.operation_order',$1,true),
                    set_config('liveventas.order_operation',$2,true)",
            &[&id.to_string(),&operation],
        ).await.unwrap();
        code(tx.batch_execute(&statement).await.unwrap_err(),"42501");
        tx.rollback().await.unwrap();
        if role == user(1) {
            PgSales::new(&mut c)
                .cancel_reservation(reservation_path(shop, user(1), id), cancel_reason())
                .await
                .unwrap();
        }
    }
    assert_eq!(reservation_stock(shop, item), "1|1");
}

#[tokio::test(flavor = "current_thread")]
async fn deposit_checks_the_database_deadline_after_waiting_for_the_order_lock() {
    let shop = tenant().await;
    let mut holder = connect().await;
    let mut writer = connect().await;
    let buyer = customer(&mut holder, shop).await;
    let item = variant(&mut holder, shop, "RELOJ-RESERVA", 1).await;
    let id = PgSales::new(&mut holder)
        .hold(sale(shop, user(1), buyer, &[(item, 1)]))
        .await
        .unwrap()
        .detail
        .order
        .id;
    admin(&format!("UPDATE liveventas_private.orders SET expires_at=clock_timestamp()+interval '1 second' WHERE tenant_id='{shop}' AND id='{id}';"));
    let tx = begin_identity(&mut holder, user(1)).await.unwrap();
    tx.query_one(
        "SELECT set_config('liveventas.expiring_order',$1,true)",
        &[&id.to_string()],
    )
    .await
    .unwrap();
    let before:bool=tx.query_one(
        "SELECT expires_at>clock_timestamp() FROM liveventas_private.orders WHERE id=$1::text::uuid FOR UPDATE",
        &[&id.to_string()],
    ).await.unwrap().get(0);
    assert!(
        before,
        "El pedido debe seguir vigente cuando se toma el lock inicial"
    );
    let mut store = PgSales::new(&mut writer);
    let (paid, ()) = tokio::join!(
        store.record_reservation_payment(
            charge(operator(shop, user(1)), id, 100),
            PaymentIntent::Regular
        ),
        async move {
            tx.simple_query("SELECT pg_sleep(1.2)").await.unwrap();
            tx.commit().await.unwrap();
        },
    );
    check_error(paid, StoreError::ReservationPaymentExpired);
    assert_eq!(
        store
            .get_reservation(user(1), shop, id)
            .await
            .unwrap()
            .detail
            .order
            .commercial_status,
        "EXPIRED"
    );
    assert_eq!(reservation_stock(shop, item), "1|0");
    assert_eq!(
        admin(&format!(
            "SELECT count(*) FROM liveventas_private.payment_entries WHERE order_id='{id}';"
        ))
        .trim(),
        "0"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn ttl_change_replays_once_and_preserves_private_owner_audit() {
    let shop = tenant().await;
    let foreign = tenant().await;
    seller(shop);
    let mut a = connect().await;
    let mut b = connect().await;
    let actor = operator(shop, user(1));
    let ttl = ReservationTtl::new(30).unwrap();
    let mut left = PgSales::new(&mut a);
    let mut right = PgSales::new(&mut b);
    assert_eq!(
        left.reservation_ttl(user(3), shop).await.unwrap(),
        ReservationTtl::DEFAULT
    );
    let (first, replay) = tokio::join!(
        left.set_reservation_ttl(actor, ttl),
        right.set_reservation_ttl(actor, ttl)
    );
    assert_eq!(first.unwrap(), ttl);
    assert_eq!(replay.unwrap(), ttl);
    let new = ReservationTtl::new(15).unwrap();
    assert_eq!(
        left.set_reservation_ttl(operator(shop, user(1)), new)
            .await
            .unwrap(),
        new
    );
    assert_eq!(left.set_reservation_ttl(actor, ttl).await.unwrap(), ttl);
    check_error(
        left.set_reservation_ttl(actor, new).await,
        StoreError::Conflict,
    );
    check_error(
        left.set_reservation_ttl(operator(shop, user(3)), new).await,
        StoreError::Forbidden,
    );
    assert_eq!(left.reservation_ttl(user(1), shop).await.unwrap(), new);
    assert_eq!(
        admin(&format!(
            "SELECT previous_ttl_minutes,ttl_minutes FROM liveventas_private.reservation_settings_requests
            WHERE tenant_id='{shop}' AND key='{}';
            SELECT count(*) FROM liveventas_private.audit_events
            WHERE tenant_id='{shop}' AND event_type='RESERVATION_TTL_CHANGED';",
            actor.key
        )).trim(),
        "1440|30\n2"
    );

    let tx = begin_identity(&mut a, user(3)).await.unwrap();
    let requests = tx
        .query(
            "SELECT key FROM liveventas_private.reservation_settings_requests",
            &[],
        )
        .await
        .unwrap();
    assert!(requests.is_empty());
    let rows = tx
        .query(
            "UPDATE liveventas_private.tenants SET reservation_ttl_minutes=60
         WHERE id=$1::text::uuid RETURNING id",
            &[&shop.to_string()],
        )
        .await
        .unwrap();
    assert!(rows.is_empty());
    let result = tx
        .execute(
            "INSERT INTO liveventas_private.reservation_settings_requests
           (tenant_id,actor_id,key,previous_ttl_minutes,ttl_minutes,request_id)
         VALUES($1::text::uuid,$2::text::uuid,gen_random_uuid(),15,15,gen_random_uuid())",
            &[&shop.to_string(), &user(3).to_string()],
        )
        .await
        .unwrap_err();
    code(result, "42501");
    tx.rollback().await.unwrap();
    let tx = begin_identity(&mut a, user(1)).await.unwrap();
    let requests = tx.query(
        "SELECT key FROM liveventas_private.reservation_settings_requests WHERE tenant_id=$1::text::uuid",
        &[&foreign.to_string()]
    ).await.unwrap();
    assert!(requests.is_empty());
    tx.rollback().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn subscription_usage_preserves_excess_and_ignores_prior_months() {
    use liveventas_application::TenancyStore;
    use liveventas_persistence::tenancy::PgTenancy;

    let shop = tenant().await;
    seller(shop);
    admin(&format!(
        "UPDATE liveventas_private.subscriptions SET plan_code='FREE' WHERE tenant_id='{shop}';
         INSERT INTO liveventas_private.order_usage(tenant_id,month_start,used)
         VALUES('{shop}',(date_trunc('month',now() AT TIME ZONE 'America/Lima')-interval '1 month')::date,50);"
    ));
    let mut client = connect().await;
    let mut store = PgTenancy::new(&mut client);
    let empty = store.subscription_usage(user(3), shop).await.unwrap();
    assert_eq!(empty.plan_code, "FREE");
    assert_eq!((empty.orders.used(), empty.orders.remaining()), (0, 30));
    assert_eq!(
        (
            empty.members.used(),
            empty.members.limit(),
            empty.members.remaining()
        ),
        (2, 1, 0)
    );
    assert_eq!(
        store.subscription_usage(user(2), shop).await,
        Err(StoreError::NotFound)
    );

    admin(&format!(
        "INSERT INTO liveventas_private.order_usage(tenant_id,month_start,used)
         VALUES('{shop}',date_trunc('month',now() AT TIME ZONE 'America/Lima')::date,31)"
    ));
    let current = store.subscription_usage(user(1), shop).await.unwrap();
    assert_eq!(current.order_month_start, empty.order_month_start);
    assert_eq!(
        (
            current.orders.used(),
            current.orders.limit(),
            current.orders.remaining()
        ),
        (31, 30, 0)
    );
}

#[tokio::test(flavor = "current_thread")]
async fn paid_period_expiration_serializes_quotas_and_preserves_existing_reservations() {
    use liveventas_persistence::tenancy::PgTenancy;
    use sha2::{Digest, Sha256};

    let shop = tenant().await;
    seller(shop);
    admin(&format!(
        "INSERT INTO liveventas_private.subscription_periods(tenant_id,plan_code,starts_at,ends_at)
         VALUES('{shop}','BUSINESS',now()-interval '1 day',now()+interval '1 day'),
               ('{shop}','PRO',now()+interval '2 days',now()+interval '1 month');"
    ));
    let mut setup = connect().await;
    let buyer = customer(&mut setup, shop).await;
    let item = variant(&mut setup, shop, "VIGENCIA-00", 2).await;
    for index in 1..20 {
        variant(&mut setup, shop, &format!("VIGENCIA-{index:02}"), 1).await;
    }
    let held = PgSales::new(&mut setup)
        .hold(sale(shop, user(3), buyer, &[(item, 1)]))
        .await
        .unwrap();
    let reservation = held.detail.order.id;
    assert_eq!(
        PgTenancy::new(&mut setup)
            .subscription_usage(user(3), shop)
            .await
            .unwrap()
            .plan_code,
        "BUSINESS"
    );
    admin(&format!(
        "UPDATE liveventas_private.order_usage SET used=30 WHERE tenant_id='{shop}'"
    ));

    let mut checkout = connect().await;
    let mut catalog = connect().await;
    let mut members = connect().await;
    let mut sales = PgSales::new(&mut checkout);
    let mut stock = PgCatalog::new(&mut catalog);
    let mut tenancy = PgTenancy::new(&mut members);
    let add = |target| AddSeller {
        user: user(1),
        tenant: shop,
        target,
        key: Uuid::new_v4(),
        request_id: Uuid::new_v4(),
    };

    let tx = begin_identity(&mut setup, user(1)).await.unwrap();
    let mut digest = Sha256::new();
    for field in ["commerce", &shop.to_string()] {
        digest.update((field.len() as u64).to_be_bytes());
        digest.update(field.as_bytes());
    }
    let lock_id = i64::from_be_bytes(digest.finalize()[..8].try_into().unwrap());
    tx.query_one("SELECT pg_advisory_xact_lock($1)", &[&lock_id])
        .await
        .unwrap();
    admin(&format!(
        "INSERT INTO liveventas_private.subscription_periods(tenant_id,plan_code,starts_at,ends_at)
         VALUES('{shop}','PRO',now()-interval '1 hour',now()+interval '1.4 seconds')"
    ));
    let plan = tenancy.subscription(user(1), shop).await.unwrap();
    assert_eq!((plan.plan_code.as_str(), plan.price_minor), ("PRO", 4900));
    let pending_variant = CreateVariant {
        actor: catalog_actor(shop),
        id: Uuid::new_v4(),
        product: ProductTarget::New {
            id: Uuid::new_v4(),
            name: ProductName::new("Alta fuera de vigencia").unwrap(),
        },
        input: VariantInput {
            sku: Sku::new("VIGENCIA-EXTRA").unwrap(),
            size: VariantLabel::new("M").unwrap(),
            color: VariantLabel::new("Azul").unwrap(),
            price: PriceMinor::new(4000).unwrap(),
        },
    };
    let (order, variant, member, ()) = tokio::join!(
        sales.confirm(sale(shop, user(1), buyer, &[(item, 1)])),
        stock.create_variant(pending_variant),
        tenancy.add_seller(add(user(2))),
        async move {
            tx.query_one(
                "SELECT pg_sleep_until((SELECT ends_at FROM liveventas_private.subscription_periods
                 WHERE tenant_id=$1::text::uuid AND starts_at<=statement_timestamp()
                 ORDER BY starts_at DESC LIMIT 1)+interval '50 milliseconds')",
                &[&shop.to_string()],
            )
            .await
            .unwrap();
            tx.commit().await.unwrap();
        },
    );
    check_error(order, StoreError::Capacity);
    check_error(variant, StoreError::Capacity);
    check_error(member, StoreError::Capacity);

    let current = tenancy.subscription_usage(user(3), shop).await.unwrap();
    assert_eq!(current.plan_code, "FREE");
    assert_eq!(
        (current.variants.used(), current.variants.limit()),
        (20, 20)
    );
    assert_eq!((current.orders.used(), current.orders.limit()), (30, 30));
    assert_eq!((current.members.used(), current.members.limit()), (2, 1));
    let view = stock
        .list_variants(
            user(3),
            shop,
            VariantSearch {
                page: CatalogPage {
                    after: Uuid::nil(),
                    limit: 21,
                },
                active: true,
                query: String::new(),
            },
        )
        .await
        .unwrap();
    assert_eq!((view.items.len(), view.max_variants), (20, 20));
    assert_eq!(reservation_stock(shop, item), "2|1");

    sales
        .record_reservation_payment(
            charge(operator(shop, user(3)), reservation, 4990),
            PaymentIntent::Regular,
        )
        .await
        .unwrap();
    let confirmed = sales
        .confirm_reservation(ReservationOrder {
            actor: operator(shop, user(3)),
            order: reservation,
        })
        .await
        .unwrap();
    assert_eq!(confirmed.detail.order.commercial_status, "CONFIRMED");
    assert_eq!(reservation_stock(shop, item), "1|0");
    assert_eq!(
        tenancy
            .subscription_usage(user(3), shop)
            .await
            .unwrap()
            .orders
            .used(),
        30
    );

    let outsider = begin_identity(&mut setup, user(2)).await.unwrap();
    let row = outsider
        .query_one(
            "SELECT (SELECT count(*) FROM liveventas_private.subscription_periods WHERE tenant_id=$1::text::uuid),
                    (SELECT count(*) FROM liveventas_private.effective_subscriptions WHERE tenant_id=$1::text::uuid)",
            &[&shop.to_string()],
        )
        .await
        .unwrap();
    assert_eq!((row.get::<_, i64>(0), row.get::<_, i64>(1)), (0, 0));
    outsider.commit().await.unwrap();
    let owner = begin_identity(&mut setup, user(1)).await.unwrap();
    let result = owner
        .execute(
            "INSERT INTO liveventas_private.subscription_periods(tenant_id,plan_code,starts_at,ends_at)
             VALUES($1::text::uuid,'PRO',now(),now()+interval '1 month')",
            &[&shop.to_string()],
        )
        .await
        .unwrap_err();
    code(result, "42501");
    owner.rollback().await.unwrap();
}
