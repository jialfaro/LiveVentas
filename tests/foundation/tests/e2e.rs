#[path = "support/driver.rs"]
mod driver;
mod support;
use driver::Driver;
use serde_json::json;
use std::{
    thread,
    time::{Duration, Instant},
};

#[test]
fn browser_login_onboarding_selection_logout_and_cross_tenant_denial() {
    let mut a = support::Browser::default();
    let (email_a, password_a, _) = support::signup(&mut a);
    a.call("POST", "/v1/auth/logout", None);
    let mut b = support::Browser::default();
    let (email_b, password_b, _) = support::signup(&mut b);
    b.call("POST", "/v1/auth/logout", None);
    let driver = Driver::new(false);
    driver.call(
        "POST",
        "/window/rect",
        Some(json!({"width":1280,"height":900})),
    );
    driver.navigate("/registro");
    assert!(driver
        .text("#signup-data-notice")
        .contains("confirmar la cuenta"));
    let email = driver.wait("#email");
    assert_eq!(
        driver.call(
            "GET",
            &format!("/element/{email}/attribute/aria-describedby"),
            None
        ),
        "signup-data-notice"
    );
    driver.login(&email_a, &password_a);
    assert!(driver.text("main").contains("Aún no tienes tiendas"));
    driver.click("nav a[href='/onboarding']");
    driver.wait("#create-store:not(:disabled)");
    driver.fill("#store-name", "Tienda E2E local");
    driver.click("#create-store");
    assert_eq!(driver.text("#selected-store"), "Tienda E2E local");
    let url = driver
        .call("GET", "/url", None)
        .as_str()
        .unwrap()
        .to_owned();
    assert!(url.starts_with(&format!("{}/tiendas/", support::ORIGIN)));
    let cookies = driver.call("GET", "/cookie", None);
    for name in ["__Host-lv_access", "__Host-lv_refresh", "__Host-lv_csrf"] {
        let cookie = cookies
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == name)
            .unwrap();
        assert_eq!(cookie["httpOnly"], true);
        assert_eq!(cookie["secure"], true);
        assert_eq!(cookie["sameSite"], "Strict");
        assert_eq!(cookie["path"], "/");
    }
    driver.screenshot("foundation-desktop.png");
    // Navegar mientras Auth está pendiente debe cancelar trabajo de la vista anterior.
    driver.network_latency(800);
    driver.click("nav a[href='/onboarding']");
    driver.click("nav a[href='/tiendas']");
    driver.click("nav a[href='/onboarding']");
    driver.wait("#create-store:not(:disabled)");
    driver.network_latency(0);
    driver.assert_no_runtime_errors();
    let mobile = Driver::new(true);
    mobile.login(&email_a, &password_a);
    mobile.navigate(url.strip_prefix(support::ORIGIN).unwrap());
    let input = mobile.wait("#seller-id");
    let rect = mobile.call("GET", &format!("/element/{input}/rect"), None);
    assert!(rect["x"].as_f64().unwrap() + rect["width"].as_f64().unwrap() <= 390.0);
    mobile.screenshot("foundation-mobile.png");
    mobile.click("#logout:not(:disabled)");
    mobile.assert_no_runtime_errors();
    drop(mobile);
    driver.click("nav a[href='/tiendas']");
    driver.wait("#store-list a");
    driver.click("#store-list a");
    assert_eq!(driver.text("#selected-store"), "Tienda E2E local");
    driver.click("#logout:not(:disabled)");
    driver.wait("#auth-submit:not(:disabled)");
    driver.login(&email_b, &password_b);
    driver.navigate(url.strip_prefix(support::ORIGIN).unwrap());
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20)
        && !driver.text("#feedback").contains("Recurso no encontrado")
    {
        thread::sleep(Duration::from_millis(150));
    }
    assert!(driver.text("#feedback").contains("Recurso no encontrado"));
    assert!(driver.elements("#selected-store").is_empty());
    driver.click("#logout:not(:disabled)");
    driver.wait("#auth-submit:not(:disabled)");
    driver.assert_no_runtime_errors();
}
