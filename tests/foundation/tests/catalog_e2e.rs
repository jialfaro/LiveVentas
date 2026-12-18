#[allow(dead_code)] // El driver compartido cubre también escenarios específicos de 001.
#[path = "support/driver.rs"]
mod driver;
mod support;

use driver::Driver;
use serde_json::json;
use std::{
    thread,
    time::{Duration, Instant},
};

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

#[test]
fn store_catalog_and_customer_reuse_work_in_desktop_and_mobile() {
    let mut signup = support::Browser::default();
    let (email, password, _) = support::signup(&mut signup);
    signup.call("POST", "/v1/auth/logout", None);

    let browser = Driver::new(false);
    browser.call(
        "POST",
        "/window/rect",
        Some(json!({"width":1280,"height":900})),
    );
    browser.login(&email, &password);
    browser.click("nav a[href='/onboarding']");
    browser.fill("#store-name", "Tienda catálogo E2E");
    browser.click("#create-store");
    assert_eq!(browser.text("#selected-store"), "Tienda catálogo E2E");
    let store = browser.call("GET", "/url", None);
    let store = store
        .as_str()
        .unwrap()
        .strip_prefix(support::ORIGIN)
        .unwrap();
    browser.click("#open-catalog");
    browser.wait("#empty-catalog");
    assert_eq!(browser.text("#variant-quota"), "0 de 20 variantes activas");
    browser.fill("#product-name", "Polo de prueba");
    browser.fill("#variant-sku", "TEST-M");
    browser.fill("#variant-size", "M");
    browser.fill("#variant-color", "Verde");
    browser.fill("#variant-price", "49,90");
    browser.click("#save-variant");
    wait_text(&browser, "#variant-results", "S/ 49.90");
    wait_text(&browser, "#variant-quota", "1 de 20");
    browser.click(".edit-variant-price");
    let heading = browser.wait("#variant-price-title");
    assert_eq!(
        browser.call("GET", "/element/active", None)["element-6066-11e4-a52e-4f735466cecf"],
        heading
    );
    browser.fill("#new-variant-price", "59,90");
    browser.click("#save-variant-price");
    wait_text(&browser, "#variant-results", "S/ 59.90");

    browser.click(".open-movements");
    let heading = browser.wait("#stock-details h2");
    let active = browser.call("GET", "/element/active", None);
    assert_eq!(active["element-6066-11e4-a52e-4f735466cecf"], heading);
    browser.fill("#stock-delta", "5");
    browser.fill("#stock-reason", "Conteo sintético");
    browser.click("#save-adjustment");
    wait_text(&browser, ".available-stock", "5");
    wait_text(&browser, "#movement-results", "Conteo sintético");
    browser.fill("#stock-delta", "-6");
    browser.fill("#stock-reason", "Retiro inválido");
    browser.click("#save-adjustment");
    wait_text(&browser, "#commerce-feedback", "no es compatible");
    assert_eq!(browser.text(".available-stock"), "5");
    let reason = browser.wait("#stock-reason");
    assert_eq!(
        browser.call("GET", &format!("/element/{reason}/property/value"), None),
        "Retiro inválido"
    );
    browser.click("#stock-details button.secondary");
    browser.click(".variant-toggle");
    browser.wait("#empty-catalog");
    browser.click("#include-inactive");
    browser.click("#search-variants");
    wait_text(&browser, "#variant-results", "TEST-M");
    browser.click(".variant-toggle");
    browser.wait("#empty-catalog");
    browser.click("#include-inactive");
    browser.fill("#variant-query", "TEST-M");
    browser.click("#search-variants");
    wait_text(&browser, "#variant-results", "TEST-M");
    browser.click(".add-variant");
    browser.fill("#variant-sku", "TEST-L");
    browser.fill("#variant-size", "L");
    browser.fill("#variant-color", "Verde");
    browser.fill("#variant-price", "50");
    browser.click("#save-variant");
    wait_text(&browser, "#variant-quota", "2 de 20");
    browser.fill("#variant-query", "Polo de prueba");
    browser.click("#search-variants");
    wait_text(&browser, "#variant-results", "TEST-L");
    browser.screenshot("catalog-desktop.png");
    browser.assert_no_runtime_errors();

    let mobile = Driver::new(true);
    mobile.login(&email, &password);
    mobile.navigate(&format!("{store}/catalogo"));
    wait_text(&mobile, "#variant-results", "TEST-M");
    let catalog = mobile.wait("#variant-results li");
    let rect = mobile.call("GET", &format!("/element/{catalog}/rect"), None);
    assert!(rect["x"].as_f64().unwrap() + rect["width"].as_f64().unwrap() <= 390.0);
    mobile.click("nav a[href$='/clientes']");
    mobile.wait("#empty-customers");
    mobile.wait("fieldset[aria-describedby='customer-data-notice']");
    assert!(mobile
        .text("#customer-data-notice")
        .contains("solo si hace falta"));
    let label = mobile.wait("label[for='customer-alias']");
    mobile.call("POST", &format!("/element/{label}/click"), Some(json!({})));
    let active = mobile.call("GET", "/element/active", None);
    let active_id = active["element-6066-11e4-a52e-4f735466cecf"]
        .as_str()
        .unwrap();
    assert_eq!(
        mobile.call("GET", &format!("/element/{active_id}/attribute/id"), None),
        "customer-alias"
    );
    mobile.call("POST","/actions",Some(json!({"actions":[{"type":"key","id":"keyboard","actions":[{"type":"keyDown","value":"\u{E004}"},{"type":"keyUp","value":"\u{E004}"}]}]})));
    let active = mobile.call("GET", "/element/active", None);
    let active_id = active["element-6066-11e4-a52e-4f735466cecf"]
        .as_str()
        .unwrap();
    assert_eq!(
        mobile.call("GET", &format!("/element/{active_id}/attribute/id"), None),
        "customer-channel"
    );
    mobile.fill("#customer-alias", "Cliente E2E");
    mobile.fill("#customer-contact", "Contacto sintético original");
    mobile.click("#save-customer");
    wait_text(&mobile, "#selected-customer", "cliente e2e");
    mobile.fill("#customer-alias", " CLIENTE E2E ");
    mobile.fill("#customer-contact", "Contacto alterno");
    mobile.click("#save-customer");
    mobile.click("#reuse-customer");
    wait_text(&mobile, "#selected-customer", "Contacto sintético original");
    mobile.fill("#customer-query", "cliente e2e");
    mobile.click("#search-customers");
    wait_text(&mobile, "#customer-results", "cliente e2e");
    let field = mobile.wait("#customer-query");
    let rect = mobile.call("GET", &format!("/element/{field}/rect"), None);
    assert!(rect["x"].as_f64().unwrap() + rect["width"].as_f64().unwrap() <= 390.0);
    mobile.screenshot("customers-mobile.png");
    mobile.assert_no_runtime_errors();
}
