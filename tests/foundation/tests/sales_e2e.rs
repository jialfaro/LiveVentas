#[allow(dead_code)] // El driver también cubre escenarios de Auth y catálogo.
#[path = "support/driver.rs"]
mod driver;
mod support;

use driver::Driver;
use serde_json::{json, Value};
use std::{
    thread,
    time::{Duration, Instant},
};
use support::{Browser, ORIGIN};
use uuid::Uuid;

fn create(browser: &Browser, path: &str, payload: Value) -> Value {
    let cookie = browser
        .cookies
        .iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect::<Vec<_>>()
        .join("; ");
    let response = support::request(
        &format!("{ORIGIN}{path}"),
        "POST",
        &[
            ("Content-Type", "application/json".into()),
            ("Origin", ORIGIN.into()),
            ("Cookie", cookie),
            ("X-CSRF-Token", browser.csrf.clone()),
            ("Idempotency-Key", Uuid::new_v4().to_string()),
        ],
        Some(&payload),
    );
    assert_eq!(response.status, 201, "El fixture sintético debe crearse");
    response.body
}

fn wait_text(browser: &Driver, selector: &str, text: &str) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(15) {
        if browser.text(selector).contains(text) {
            return;
        }
        thread::sleep(Duration::from_millis(125));
    }
    panic!("No apareció el estado esperado en {selector}");
}

fn tab(browser: &Driver, panel: &str) {
    browser.click(&format!(".sales-nav button[aria-controls='{panel}']"));
}

#[test]
fn owner_and_seller_complete_a_live_sale_on_desktop_and_mobile() {
    let mut owner = Browser::default();
    let mut seller = Browser::default();
    let (owner_email, owner_password, _) = support::signup(&mut owner);
    let (seller_email, seller_password, seller_id) = support::signup(&mut seller);
    let tenant = create(&owner, "/v1/tenants", json!({"name":"Ventas E2E"}))["id"]
        .as_str()
        .unwrap()
        .parse::<Uuid>()
        .unwrap();
    let api = format!("/v1/tenants/{tenant}");
    let root = format!("/tiendas/{tenant}");
    let variant = create(
        &owner,
        &format!("{api}/products"),
        json!({
            "name":"Polo de prueba","variant":{"sku":"LIVE-M","size":"M","color":"Azul","price_minor":4990},
        }),
    );
    let variant = variant["id"].as_str().unwrap();
    create(
        &owner,
        &format!("{api}/variants/{variant}/adjustments"),
        json!({
            "delta_on_hand":3,"reason":"Conteo de prueba",
        }),
    );
    create(
        &owner,
        &format!("{api}/customers"),
        json!({"handle":"@compradora-e2e","channel":"TIKTOK"}),
    );

    let desktop = Driver::new(false);
    desktop.call(
        "POST",
        "/window/rect",
        Some(json!({"width":1280,"height":900})),
    );
    desktop.login(&owner_email, &owner_password);
    desktop.navigate(&root);
    wait_text(&desktop, "#subscription-plan", "Plan FREE");
    assert_eq!(desktop.text("#subscription-variants"), "1 de 20");
    assert_eq!(desktop.text("#subscription-orders"), "0 de 30");
    assert_eq!(desktop.text("#subscription-members"), "1 de 1");
    desktop.click("#open-sales");
    desktop.wait("#checkout-title");
    assert_eq!(desktop.text("#sale-origin"), "Venta manual");
    tab(&desktop, "transmisiones-panel");
    desktop.wait("#empty-live");
    desktop.fill("#live-name", "Directo de prueba");
    desktop.click("#start-live");
    wait_text(&desktop, "#live-results", "Directo de prueba");
    desktop.click(".use-live");
    assert!(desktop.text("#sale-origin").contains("Directo de prueba"));
    desktop.fill("#sale-customer-query", "compradora-e2e");
    desktop.click("#sale-search-customers");
    desktop.click(".pick-buyer");
    desktop.fill("#sale-variant-query", "LIVE-M");
    desktop.click("#sale-search-variants");
    desktop.click(".pick-variant");
    desktop.fill(".sale-qty", "2");
    wait_text(&desktop, "#sale-estimate", "S/ 99.80");
    tab(&desktop, "transmisiones-panel");
    tab(&desktop, "venta-panel");
    assert!(desktop.text("#sale-buyer").contains("@compradora-e2e"));
    assert!(desktop.text("#sale-estimate").contains("S/ 99.80"));
    desktop.screenshot("sales-desktop.png");
    desktop.click("#confirm-sale");
    wait_text(&desktop, "#sale-confirmed", "S/ 99.80");
    desktop.click("#open-confirmed-order");
    wait_text(&desktop, "#order-balance", "S/ 99.80");
    desktop.wait("#fulfillment-blocked");
    assert!(desktop.elements("[data-stage]").is_empty());
    desktop.fill("#payment-amount", "19,80");
    desktop.wait("#payment-reference[aria-describedby='payment-reference-notice']");
    desktop.fill("#payment-reference", "Referencia sintética");
    desktop.click("#save-payment");
    wait_text(&desktop, "#order-balance", "S/ 80.00");
    assert!(desktop.text("#payment-results").contains("S/ 19.80"));
    let current = owner.call("GET", &format!("{api}/variants?q=LIVE-M"), None);
    assert_eq!(current.body["items"][0]["available"], 1);
    let stored = owner.call("GET", &format!("{api}/orders"), None);
    assert!(stored.body["items"][0]["live_session_id"].is_string());
    assert_eq!(stored.body["items"][0]["channel"], "TIKTOK");
    tab(&desktop, "transmisiones-panel");
    desktop.click(".close-live");
    desktop.wait("#empty-live");
    desktop.assert_no_runtime_errors();

    let mobile = Driver::new(true);
    mobile.login(&seller_email, &seller_password);
    let sales = format!("{root}/ventas");
    mobile.navigate(&sales);
    wait_text(&mobile, "main p[role='status']", "no encontrado");
    assert!(mobile.elements("#checkout-title").is_empty());
    support::fixture_plan(tenant);
    create(
        &owner,
        &format!("{api}/memberships"),
        json!({"user_id":seller_id}),
    );
    mobile.navigate(&sales);
    mobile.wait("#checkout-title");
    tab(&mobile, "pedidos-panel");
    mobile.click(".open-order");
    wait_text(&mobile, "#order-balance", "S/ 80.00");

    let heading = mobile.wait("#order-detail h3");
    assert_eq!(
        mobile.call("GET", "/element/active", None)["element-6066-11e4-a52e-4f735466cecf"],
        heading
    );
    let rect = mobile.call("GET", &format!("/element/{heading}/rect"), None);
    assert!(rect["x"].as_f64().unwrap() + rect["width"].as_f64().unwrap() <= 390.0);

    mobile.fill("#payment-amount", "80,01");
    mobile.click("#save-payment");
    wait_text(&mobile, "#commerce-feedback", "dentro del saldo");
    let amount = mobile.wait("#payment-amount");
    assert_eq!(
        mobile.call("GET", &format!("/element/{amount}/property/value"), None),
        "80,01"
    );
    mobile.fill("#payment-amount", "80");
    mobile.click("#save-payment");
    wait_text(&mobile, "#order-balance", "S/ 0.00");
    for (stage, label) in [
        ("PREPARING", "En preparación"),
        ("SHIPPED", "Despachado"),
        ("DELIVERED", "Entregado"),
    ] {
        mobile.click(&format!("[data-stage='{stage}']"));
        wait_text(&mobile, "#order-stage", label);
    }
    assert_eq!(mobile.elements("#fulfillment-history li").len(), 3);
    tab(&mobile, "resumen-panel");
    wait_text(&mobile, "#report-sales", "S/ 99.80");
    wait_text(&mobile, "#report-collected", "S/ 99.80");
    assert_eq!(mobile.text("#report-pending"), "0");
    mobile.click("#prepare-sales-csv");
    let link = mobile.wait("#download-sales-csv[aria-describedby='sales-csv-notice']");
    assert!(mobile
        .text("#sales-csv-notice")
        .contains("alias de compradores"));
    let filename = mobile.call("GET", &format!("/element/{link}/attribute/download"), None);
    assert!(filename.as_str().unwrap().ends_with("-p1.csv"));
    let href = mobile.call("GET", &format!("/element/{link}/attribute/href"), None);
    assert!(href.as_str().unwrap().starts_with("blob:"));
    mobile.screenshot("sales-mobile.png");
    let download_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../test-results")
        .join(format!("sales-csv-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&download_dir).unwrap();
    let download_dir = download_dir.canonicalize().unwrap();
    mobile.call(
        "POST",
        "/goog/cdp/execute",
        Some(json!({"cmd":"Browser.setDownloadBehavior","params":{
            "behavior":"allow", "downloadPath":download_dir,
        }})),
    );
    mobile.click("#download-sales-csv");
    let downloaded = download_dir.join(filename.as_str().unwrap());
    let start = Instant::now();
    while !downloaded.is_file() && start.elapsed() < Duration::from_secs(5) {
        thread::sleep(Duration::from_millis(100));
    }
    let content = std::fs::read_to_string(downloaded).expect("CSV descargado por el navegador");
    assert!(content.starts_with("pedido_id,alias,fecha_utc,canal,etapa"));
    assert!(content.contains("\"'@compradora-e2e\""));
    assert!(content.contains("\"DELIVERED\",PEN,9980,9980,0"));
    mobile.assert_no_runtime_errors();

    tab(&desktop, "venta-panel");
    wait_text(&desktop, "#venta-panel", "Esta transmisión cerró.");
    desktop.click("#sale-use-manual");
    assert_eq!(desktop.text("#sale-origin"), "Venta manual");
    desktop.fill("#sale-customer-query", "compradora-e2e");
    desktop.click("#sale-search-customers");
    desktop.click(".pick-buyer");
    desktop.fill("#sale-variant-query", "LIVE-M");
    desktop.click("#sale-search-variants");
    desktop.click(".pick-variant");
    desktop.click("#confirm-sale");
    wait_text(&desktop, "#sale-confirmed", "S/ 49.90");
    let orders = owner.call("GET", &format!("{api}/orders"), None);
    let manual = orders.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|order| order["channel"] == "MANUAL")
        .expect("Venta manual confirmada");
    assert!(manual["live_session_id"].is_null());
    assert_eq!(manual["total_minor"], 4990);
    desktop.assert_no_runtime_errors();
}

#[test]
fn owner_manages_reservations_from_the_sales_workspace() {
    let mut owner = Browser::default();
    let (email, password, _) = support::signup(&mut owner);
    let shop = create(&owner, "/v1/tenants", json!({"name":"Reservas E2E"}));
    let tenant = shop["id"].as_str().unwrap();
    let api = format!("/v1/tenants/{tenant}");
    let variant = create(
        &owner,
        &format!("{api}/products"),
        json!({"name":"Polo de reserva","variant":{"sku":"RES-E2E","size":"M","color":"Azul","price_minor":4000}}),
    );
    let id = variant["id"].as_str().unwrap();
    create(
        &owner,
        &format!("{api}/variants/{id}/adjustments"),
        json!({"delta_on_hand":5,"reason":"Conteo de prueba"}),
    );
    create(
        &owner,
        &format!("{api}/customers"),
        json!({"handle":"reservas-e2e","channel":"MANUAL"}),
    );

    let browser = Driver::new(false);
    browser.call(
        "POST",
        "/window/rect",
        Some(json!({"width":1280,"height":900})),
    );
    browser.login(&email, &password);
    browser.navigate(&format!("/tiendas/{tenant}/ventas"));
    browser.wait("#checkout-title");
    tab(&browser, "reservas-panel");
    browser.wait("#empty-reservations");
    browser.click(".reservation-settings summary");
    wait_text(&browser, "#reservation-ttl-current", "1440");
    browser.fill("#reservation-ttl", "90");
    browser.click("#save-reservation-ttl");
    wait_text(&browser, "#reservation-ttl-current", "90 minutos");

    let reserve = |quantity: &str| {
        tab(&browser, "venta-panel");
        browser.fill("#sale-customer-query", "reservas-e2e");
        browser.click("#sale-search-customers");
        browser.click(".pick-buyer");
        browser.fill("#sale-variant-query", "RES-E2E");
        browser.click("#sale-search-variants");
        browser.click(".pick-variant");
        browser.fill(".sale-qty", quantity);
        browser.click("#create-reservation");
        wait_text(&browser, "#reservation-created", "Vence el");
        browser.click("#open-created-reservation");
        wait_text(&browser, "#reservation-status", "Activa");
    };

    reserve("2");
    assert_eq!(browser.text("#reservation-balance"), "S/ 80.00");
    let retained = owner.call("GET", &format!("{api}/variants?q=RES-E2E"), None);
    assert_eq!(retained.body["items"][0]["on_hand"], 5);
    assert_eq!(retained.body["items"][0]["reserved"], 2);
    let heading = browser.wait("#reservation-detail-title");
    assert_eq!(
        browser.call("GET", "/element/active", None)["element-6066-11e4-a52e-4f735466cecf"],
        heading
    );
    browser.fill("#deposit-amount", "20,00");
    browser.click("#save-deposit");
    wait_text(&browser, "#reservation-balance", "S/ 60.00");
    assert!(browser
        .text("#reservation-receipts")
        .contains("Sin validez bancaria"));
    browser.fill("#deposit-amount", "60");
    browser.click("#save-deposit");
    wait_text(&browser, "#reservation-balance", "S/ 0.00");
    browser.click("#confirm-reservation");
    wait_text(&browser, "#reservation-status", "Confirmada");
    browser.click("#reservation-open-order");
    wait_text(&browser, "#order-balance", "S/ 0.00");

    reserve("1");
    browser.fill("#deposit-amount", "10");
    browser.click("#save-deposit");
    wait_text(&browser, "#reservation-paid", "S/ 10.00");
    browser.fill("#reservation-cancel-reason", "Cancelación sintética");
    let cancel = browser.elements("#cancel-reservation").remove(0);
    assert_eq!(
        browser.call("GET", &format!("/element/{cancel}/enabled"), None),
        false
    );
    browser.click("#accept-cancel-reservation");
    browser.click("#cancel-reservation");
    wait_text(&browser, "#reservation-status", "En revisión");
    assert!(browser
        .text("#reservation-review")
        .contains("conserva el stock"));
    browser.wait("#refund-reference[aria-describedby='refund-reference-notice']");
    browser.fill("#refund-amount", "10");
    let refund = browser.elements("#save-refund").remove(0);
    assert_eq!(
        browser.call("GET", &format!("/element/{refund}/enabled"), None),
        false
    );
    browser.click("#accept-external-refund");
    browser.click("#save-refund");
    wait_text(&browser, "#reservation-paid", "S/ 0.00");
    assert!(browser
        .text("#reservation-refunds")
        .contains("devolución externa"));
    browser.fill(
        "#reservation-cancel-reason",
        "Devolución sintética completada",
    );
    browser.click("#accept-cancel-reservation");
    browser.click("#cancel-reservation");
    wait_text(&browser, "#reservation-status", "Cancelada");
    browser.click("#reservation-filter option[value='CONFIRMED']");
    wait_text(&browser, "#reservation-results", "Confirmada");
    assert!(!browser.text("#reservation-results").contains("Cancelada"));
    let inventory = owner.call("GET", &format!("{api}/variants?q=RES-E2E"), None);
    assert_eq!(inventory.body["items"][0]["on_hand"], 3);
    assert_eq!(inventory.body["items"][0]["reserved"], 0);
    browser.assert_no_runtime_errors();
}

#[test]
fn seller_and_owner_manage_live_reservations_on_mobile() {
    let mut owner = Browser::default();
    let mut seller = Browser::default();
    let (owner_email, owner_password, _) = support::signup(&mut owner);
    let (seller_email, seller_password, seller_id) = support::signup(&mut seller);
    let shop = create(&owner, "/v1/tenants", json!({"name":"Reservas móvil"}));
    let tenant: Uuid = serde_json::from_value(shop["id"].clone()).unwrap();
    support::fixture_plan(tenant);
    let api = format!("/v1/tenants/{tenant}");
    let sales = format!("/tiendas/{tenant}/ventas");
    create(
        &owner,
        &format!("{api}/memberships"),
        json!({"user_id":seller_id}),
    );
    let variant = create(
        &owner,
        &format!("{api}/products"),
        json!({"name":"Polo móvil","variant":{"sku":"RES-MOVIL","size":"M","color":"Verde","price_minor":4000}}),
    );
    let id = variant["id"].as_str().unwrap();
    create(
        &owner,
        &format!("{api}/variants/{id}/adjustments"),
        json!({"delta_on_hand":5,"reason":"Conteo sintético"}),
    );
    let customer = create(
        &owner,
        &format!("{api}/customers"),
        json!({"handle":"reservas-movil","channel":"TIKTOK"}),
    );

    let mobile = Driver::new(true);
    mobile.login(&seller_email, &seller_password);
    mobile.navigate(&sales);
    mobile.wait("#checkout-title");
    tab(&mobile, "transmisiones-panel");
    mobile.fill("#live-name", "Directo móvil");
    mobile.click("#start-live");
    wait_text(&mobile, "#live-results", "Directo móvil");
    mobile.click(".use-live");
    mobile.fill("#sale-customer-query", "reservas-movil");
    mobile.click("#sale-search-customers");
    mobile.click(".pick-buyer");
    mobile.fill("#sale-variant-query", "RES-MOVIL");
    mobile.click("#sale-search-variants");
    mobile.click(".pick-variant");
    mobile.fill(".sale-qty", "2");
    mobile.click("#create-reservation");
    wait_text(&mobile, "#reservation-created", "S/ 80.00");
    mobile.click("#open-created-reservation");
    wait_text(&mobile, "#reservation-status", "Activa");
    let heading = mobile.wait("#reservation-detail-title");
    assert_eq!(
        mobile.call("GET", "/element/active", None)["element-6066-11e4-a52e-4f735466cecf"],
        heading
    );
    let panel = mobile.wait("#reservation-detail");
    let rect = mobile.call("GET", &format!("/element/{panel}/rect"), None);
    let x = rect["x"].as_f64().unwrap();
    assert!(x >= 0.0 && x + rect["width"].as_f64().unwrap() <= 390.0);
    assert!(mobile.text("#reservation-deadline").contains("Lima"));
    mobile.click(".reservation-settings summary");
    wait_text(&mobile, "#reservation-ttl-current", "1440 minutos");
    assert!(mobile.elements("#save-reservation-ttl").is_empty());
    assert!(mobile.elements("#confirm-reservation").is_empty());

    mobile.fill("#deposit-amount", "20,00");
    mobile.click("#save-deposit");
    wait_text(&mobile, "#reservation-balance", "S/ 60.00");
    assert!(mobile
        .text("#reservation-receipts")
        .contains("Sin validez bancaria"));
    mobile.fill("#deposit-amount", "60,01");
    mobile.click("#save-deposit");
    wait_text(&mobile, "#commerce-feedback", "dentro del saldo pendiente");
    assert_eq!(mobile.text("#reservation-balance"), "S/ 60.00");
    mobile.fill("#deposit-amount", "60");
    mobile.click("#save-deposit");
    wait_text(&mobile, "#reservation-balance", "S/ 0.00");
    mobile.click("#confirm-reservation");
    wait_text(&mobile, "#reservation-status", "Confirmada");
    mobile.click("#reservation-open-order");
    wait_text(&mobile, "#order-balance", "S/ 0.00");
    let confirmed = seller.call("GET", &format!("{api}/orders"), None);
    assert_eq!(confirmed.body["items"][0]["channel"], "TIKTOK");
    assert!(confirmed.body["items"][0]["live_session_id"].is_string());

    let fixture = || {
        let row = create(
            &owner,
            &format!("{api}/orders"),
            json!({"kind":"RESERVATION","customer_id":customer["id"],"items":[{"variant_id":id,"qty":1}]}),
        );
        serde_json::from_value::<Uuid>(row["order"]["id"].clone()).unwrap()
    };
    let unpaid = fixture();
    let paid = fixture();
    create(
        &owner,
        &format!("{api}/orders/{paid}/payments"),
        json!({"method":"YAPE","amount_minor":1000}),
    );
    support::fixture_expire(tenant, unpaid, paid);

    tab(&mobile, "reservas-panel");
    mobile.click("#reservation-filter option[value='EXPIRED']");
    wait_text(&mobile, "#reservation-results", "Vencida sin abono");
    mobile.click(".open-reservation");
    wait_text(&mobile, "#reservation-status", "Vencida sin abono");
    assert!(mobile.elements("#save-deposit").is_empty());
    mobile.click("#reservation-filter option[value='REVIEW_REQUIRED']");
    wait_text(&mobile, "#reservation-results", "En revisión");
    mobile.click(".open-reservation");
    wait_text(&mobile, "#reservation-review", "conserva el stock");
    assert_eq!(mobile.text("#reservation-paid"), "S/ 10.00");
    for action in [
        "#save-deposit",
        "#save-refund",
        "#cancel-reservation",
        "#confirm-reservation",
    ] {
        assert!(mobile.elements(action).is_empty());
    }
    let retained = seller.call("GET", &format!("{api}/variants?q=RES-MOVIL"), None);
    assert_eq!(retained.body["items"][0]["on_hand"], 3);
    assert_eq!(retained.body["items"][0]["reserved"], 1);
    mobile.assert_no_runtime_errors();
    drop(mobile);

    let mobile = Driver::new(true);
    mobile.login(&owner_email, &owner_password);
    mobile.navigate(&sales);
    mobile.wait("#checkout-title");
    tab(&mobile, "reservas-panel");
    mobile.click("#reservation-filter option[value='REVIEW_REQUIRED']");
    wait_text(&mobile, "#reservation-results", "En revisión");
    mobile.click(".open-reservation");
    mobile.fill("#refund-amount", "10");
    mobile.click("#accept-external-refund");
    mobile.click("#save-refund");
    wait_text(&mobile, "#reservation-paid", "S/ 0.00");
    mobile.fill("#reservation-cancel-reason", "Devolución ya efectuada");
    mobile.click("#accept-cancel-reservation");
    mobile.click("#cancel-reservation");
    wait_text(&mobile, "#reservation-status", "Cancelada");
    let inventory = owner.call("GET", &format!("{api}/variants?q=RES-MOVIL"), None);
    assert_eq!(inventory.body["items"][0]["on_hand"], 3);
    assert_eq!(inventory.body["items"][0]["reserved"], 0);
    mobile.assert_no_runtime_errors();

    let events = support::fixture_reservation_audit(tenant);
    for (event, count) in [
        ("CREATE_RESERVATION", 3),
        ("RECORD_PAYMENT", 3),
        ("CONFIRM_RESERVATION", 1),
        ("RESERVATION_EXPIRED", 1),
        ("RESERVATION_REVIEW_REQUIRED", 1),
        ("RECORD_REFUND", 1),
        ("CANCEL_RESERVATION", 1),
    ] {
        assert_eq!(events[event], count, "Auditoría de {event}");
    }
}
