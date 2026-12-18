//! Demo de T014 con una tienda y tres identidades sintéticas en un stack limpio.
#[allow(dead_code)]
#[path = "support/driver.rs"]
mod driver;
#[path = "support/operator_mfa.rs"]
mod operator_mfa;
mod support;

use driver::Driver;
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::Path,
    time::{Duration, Instant},
};
use support::{Browser, ORIGIN};
use uuid::Uuid;

const SHOP: &str = "Tienda Costa Demo";
const SKU: &str = "DEMO-M";
const BUYER: &str = "compradora-demo";
const LIVE: &str = "Directo de demostración";

fn created(browser: &Browser, path: &str, data: Value) -> Value {
    let cookies = browser
        .cookies
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("; ");
    let response = support::request(
        &format!("{ORIGIN}{path}"),
        "POST",
        &[
            ("Origin", ORIGIN.into()),
            ("Content-Type", "application/json".into()),
            ("X-CSRF-Token", browser.csrf.clone()),
            ("Idempotency-Key", Uuid::new_v4().to_string()),
            ("Cookie", cookies),
        ],
        Some(&data),
    );
    assert_eq!(response.status, 201, "{}", response.body["code"]);
    response.body
}

fn wait_text(driver: &Driver, selector: &str, expected: &str) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(15) {
        if driver.text(selector).contains(expected) {
            return;
        }
        std::thread::sleep(Duration::from_millis(125));
    }
    panic!("Falta el estado {expected} en {selector}");
}

fn tab(driver: &Driver, panel: &str) {
    driver.click(&format!(".sales-nav button[aria-controls='{panel}']"));
}

fn fill_checkout(driver: &Driver, quantity: &str) {
    driver.fill("#sale-customer-query", BUYER);
    driver.click("#sale-search-customers");
    driver.click(".pick-buyer");
    driver.fill("#sale-variant-query", SKU);
    driver.click("#sale-search-variants");
    driver.click(".pick-variant");
    driver.fill(".sale-qty", quantity);
}

fn deliver(driver: &Driver) {
    for (stage, label) in [("PREPARING", "En preparación"), ("DELIVERED", "Entregado")] {
        driver.click(&format!("[data-stage='{stage}']"));
        wait_text(driver, "#order-stage", label);
    }
}

fn download_csv(driver: &Driver, destination: &Path) -> String {
    driver.click("#prepare-sales-csv");
    let link = driver.wait("#download-sales-csv");
    let filename = driver.call("GET", &format!("/element/{link}/attribute/download"), None);
    let filename = filename.as_str().unwrap();
    assert!(filename.starts_with("pedidos-") && filename.ends_with("-p1.csv"));
    assert!(Path::new(filename)
        .file_name()
        .is_some_and(|name| name == filename));
    let destination = destination.canonicalize().unwrap();
    driver.call("POST", "/goog/cdp/execute", Some(json!({
        "cmd":"Browser.setDownloadBehavior","params":{"behavior":"allow","downloadPath":destination}
    })));
    driver.click("#download-sales-csv");
    let file = destination.join(filename);
    let started = Instant::now();
    while !file.is_file() && started.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(100));
    }
    fs::read_to_string(file).expect("CSV descargado desde la interfaz")
}

#[test]
fn demo_single_shop_from_activation_to_export() {
    let container =
        std::env::var("LIVEVENTAS_TEST_DB_CONTAINER").expect("Ejecutar cargo xtask demo-local");
    assert!(container
        .strip_prefix("supabase_db_liveventas-clean-")
        .is_some_and(
            |suffix| suffix.len() == 8 && suffix.bytes().all(|byte| byte.is_ascii_hexdigit())
        ));
    assert_eq!(
        std::env::var("LIVEVENTAS_TEST_AUTH_URL").as_deref(),
        Ok("http://127.0.0.1:54341")
    );
    let mut owner = Browser::default();
    let mut seller = Browser::default();
    let mut operator = Browser::default();
    let (owner_email, owner_password, _) = support::signup(&mut owner);
    let (seller_email, seller_password, seller_id) = support::signup(&mut seller);
    let (operator_email, operator_password, operator_id) = support::signup(&mut operator);

    let desktop = Driver::new(false);
    desktop.call(
        "POST",
        "/window/rect",
        Some(json!({"width":1280,"height":900})),
    );
    desktop.login(&owner_email, &owner_password);
    desktop.click("nav a[href='/onboarding']");
    desktop.fill("#store-name", SHOP);
    desktop.click("#create-store");
    wait_text(&desktop, "#selected-store", SHOP);
    wait_text(&desktop, "#subscription-plan", "Plan FREE");
    assert_eq!(desktop.text("#subscription-members"), "1 de 1");
    let owner_stores = owner.call("GET", "/v1/tenants", None);
    assert_eq!(owner_stores.body["items"].as_array().unwrap().len(), 1);
    let id: Uuid = serde_json::from_value(owner_stores.body["items"][0]["id"].clone()).unwrap();
    let api = format!("/v1/tenants/{id}");
    let store = format!("/tiendas/{id}");
    let sales = format!("{store}/ventas");
    assert_eq!(seller.call("GET", &api, None).status, 404);

    let totp = operator_mfa::Totp::enroll(&operator);
    support::fixture_operator(operator_id, Some(totp.id));
    let admin = Driver::new(false);
    admin.navigate("/admin");
    admin.fill("#admin-email", &operator_email);
    admin.fill("#admin-password", &operator_password);
    admin.click("#admin-login");
    admin.wait("#admin-totp");
    admin.fill("#admin-totp", &totp.code());
    admin.click("#admin-verify");
    admin.click(&format!("[data-shop='{id}'] button"));
    admin.click("#admin-paid");
    admin.click("#admin-activate");
    wait_text(&admin, "#admin-history li strong", "PRO");
    admin.click("#admin-logout");
    admin.wait("#admin-email");
    admin.assert_no_runtime_errors();
    drop(admin);
    support::fixture_operator(operator_id, None);

    desktop.navigate(&store);
    wait_text(&desktop, "#subscription-plan", "Plan PRO");
    desktop.fill("#seller-id", &seller_id.to_string());
    desktop.click("form:has(#seller-id) button");
    wait_text(&desktop, "#subscription-members", "2 de 3");
    let variant = created(
        &owner,
        &format!("{api}/products"),
        json!({"name":"Polo de demostración","variant":{"sku":SKU,"size":"M","color":"Azul","price_minor":4990}}),
    );
    let variant = variant["id"].as_str().unwrap();
    created(
        &owner,
        &format!("{api}/variants/{variant}/adjustments"),
        json!({"delta_on_hand":5,"reason":"Stock sintético inicial"}),
    );
    created(
        &owner,
        &format!("{api}/customers"),
        json!({"handle":BUYER,"channel":"TIKTOK"}),
    );
    desktop.click("#open-sales");
    tab(&desktop, "transmisiones-panel");
    desktop.fill("#live-name", LIVE);
    desktop.click("#start-live");
    wait_text(&desktop, "#live-results", LIVE);

    let mobile = Driver::new(true);
    mobile.login(&seller_email, &seller_password);
    mobile.navigate(&sales);
    tab(&mobile, "transmisiones-panel");
    mobile.click(".use-live");
    wait_text(&mobile, "#sale-origin", LIVE);

    if let Some(access_path) = std::env::var_os("LIVEVENTAS_DEMO_REVIEW_ACCESS") {
        let stock = owner.call("GET", &format!("{api}/variants?q={SKU}"), None);
        assert_eq!(stock.body["items"][0]["available"], 5);
        assert_eq!(stock.body["items"][0]["reserved"], 0);
        desktop.assert_no_runtime_errors();
        mobile.assert_no_runtime_errors();
        let mut access = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(access_path)
            .expect("Crear acceso sintético de la revisión");
        writeln!(
            access,
            "Tienda Costa Demo\n\nInicio de sesión {ORIGIN}/login\nVentas {ORIGIN}{sales}\n\nPropietario\nCorreo {owner_email}\nContraseña {owner_password}\n\nVendedor\nCorreo {seller_email}\nContraseña {seller_password}"
        )
        .expect("Guardar acceso sintético de la revisión");
        return;
    }

    let artifact = format!("demo-local/{}", Uuid::new_v4().simple());
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../test-results")
        .join(&artifact);
    fs::create_dir_all(&folder).unwrap();
    fill_checkout(&mobile, "2");
    mobile.click("#confirm-sale");
    wait_text(&mobile, "#sale-confirmed", "S/ 99.80");
    mobile.click("#open-confirmed-order");
    mobile.fill("#payment-amount", "99,80");
    mobile.click("#save-payment");
    wait_text(&mobile, "#order-balance", "S/ 0.00");
    deliver(&mobile);

    tab(&mobile, "venta-panel");
    fill_checkout(&mobile, "1");
    mobile.click("#create-reservation");
    wait_text(&mobile, "#reservation-created", "S/ 49.90");
    mobile.click("#open-created-reservation");
    mobile.fill("#deposit-amount", "20");
    mobile.click("#save-deposit");
    wait_text(&mobile, "#reservation-balance", "S/ 29.90");
    mobile.screenshot(&format!("{artifact}/reserva-movil.png"));
    let retained = owner.call("GET", &format!("{api}/variants?q={SKU}"), None);
    assert_eq!(retained.body["items"][0]["on_hand"], 3);
    assert_eq!(retained.body["items"][0]["reserved"], 1);
    assert_eq!(retained.body["items"][0]["available"], 2);

    tab(&desktop, "transmisiones-panel");
    desktop.click(".close-live");
    desktop.wait("#empty-live");
    mobile.fill("#deposit-amount", "29,90");
    mobile.click("#save-deposit");
    wait_text(&mobile, "#reservation-balance", "S/ 0.00");
    mobile.click("#confirm-reservation");
    wait_text(&mobile, "#reservation-status", "Confirmada");
    mobile.click("#reservation-open-order");
    wait_text(&mobile, "#order-balance", "S/ 0.00");
    deliver(&mobile);

    desktop.navigate(&sales);
    tab(&desktop, "resumen-panel");
    wait_text(&desktop, "#report-sales", "S/ 149.70");
    assert_eq!(desktop.text("#report-collected"), "S/ 149.70");
    assert_eq!(desktop.text("#report-pending"), "0");
    let export = download_csv(&desktop, &folder);
    assert_eq!(export.lines().count(), 3);
    let rows: Vec<_> = export.lines().skip(1).collect();
    for amount in [4990, 9980] {
        assert!(rows.iter().any(|row| row.contains(BUYER)
            && row.ends_with(&format!("\"DELIVERED\",PEN,{amount},{amount},0"))));
    }
    desktop.screenshot(&format!("{artifact}/cierre-escritorio.png"));
    desktop.navigate(&store);
    wait_text(&desktop, "#subscription-orders", "2 de 1000");
    assert_eq!(desktop.text("#subscription-members"), "2 de 3");
    let stock = owner.call("GET", &format!("{api}/variants?q={SKU}"), None);
    assert_eq!(stock.body["items"][0]["on_hand"], 2);
    assert_eq!(stock.body["items"][0]["reserved"], 0);
    desktop.assert_no_runtime_errors();
    mobile.assert_no_runtime_errors();
    println!("Demo OK: 1 tienda, 1 live cerrado, 2 pedidos entregados, S/ 149.70 cobrados, 2 unidades libres y CSV de 2 filas.");
    println!("Artefactos sintéticos: test-results/{artifact}");
}
