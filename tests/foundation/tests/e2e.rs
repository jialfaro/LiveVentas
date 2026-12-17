mod support;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    thread,
    time::{Duration, Instant},
};

struct Driver {
    id: String,
}
impl Driver {
    fn new(mobile: bool) -> Self {
        let mut capabilities = json!({"capabilities":{"alwaysMatch":{"browserName":"chrome","acceptInsecureCerts":true,"goog:chromeOptions":{"args":["--headless=new","--disable-dev-shm-usage","--no-sandbox"]}}}});
        capabilities["capabilities"]["alwaysMatch"]["goog:loggingPrefs"] = json!({"browser":"ALL"});
        if mobile {
            capabilities["capabilities"]["alwaysMatch"]["goog:chromeOptions"]["mobileEmulation"] =
                json!({"deviceMetrics":{"width":390,"height":844,"pixelRatio":1}});
        }
        if let Ok(binary) = std::env::var("CHROME_BINARY") {
            capabilities["capabilities"]["alwaysMatch"]["goog:chromeOptions"]["binary"] =
                json!(binary);
        }
        let reply = support::request(
            "http://127.0.0.1:9515/session",
            "POST",
            &[("Content-Type", "application/json".into())],
            Some(&capabilities),
        );
        assert_eq!(reply.status, 200, "ChromeDriver local compatible requerido");
        Self {
            id: reply.body["value"]["sessionId"].as_str().unwrap().into(),
        }
    }
    fn call(&self, method: &str, path: &str, body: Option<Value>) -> Value {
        let reply = support::request(
            &format!("http://127.0.0.1:9515/session/{}{path}", self.id),
            method,
            &[("Content-Type", "application/json".into())],
            body.as_ref(),
        );
        assert_eq!(
            reply.status, 200,
            "Comando WebDriver {method} {path} falló; respuesta privada omitida"
        );
        reply.body["value"].clone()
    }
    fn navigate(&self, path: &str) {
        self.call(
            "POST",
            "/url",
            Some(json!({"url":format!("{}{path}",support::ORIGIN)})),
        );
    }
    fn assert_no_runtime_errors(&self) {
        let entries = self.call("POST", "/log", Some(json!({"type":"browser"})));
        let failures = entries
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| {
                let message = entry["message"].as_str().unwrap_or("").to_lowercase();
                ["panicked", "runtimeerror", "uncaught", "disposed"]
                    .iter()
                    .any(|pattern| message.contains(pattern))
            })
            .count();
        assert_eq!(
            failures, 0,
            "Errores de runtime en navegador; contenido omitido para no registrar datos privados"
        );
    }
    fn network_latency(&self, millis: u64) {
        self.call(
            "POST",
            "/goog/cdp/execute",
            Some(json!({"cmd":"Network.enable","params":{}})),
        );
        self.call("POST","/goog/cdp/execute",Some(json!({"cmd":"Network.emulateNetworkConditions","params":{"offline":false,"latency":millis,"downloadThroughput":1048576,"uploadThroughput":1048576}})));
    }
    fn elements(&self, selector: &str) -> Vec<String> {
        self.call(
            "POST",
            "/elements",
            Some(json!({"using":"css selector","value":selector})),
        )
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            e["element-6066-11e4-a52e-4f735466cecf"]
                .as_str()
                .unwrap()
                .into()
        })
        .collect()
    }
    fn wait(&self, selector: &str) -> String {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(25) {
            if let Some(id) = self.elements(selector).first() {
                if self.call("GET", &format!("/element/{id}/displayed"), None) == true
                    && self.call("GET", &format!("/element/{id}/enabled"), None) == true
                {
                    return id.clone();
                }
            }
            thread::sleep(Duration::from_millis(150));
        }
        panic!("Elemento visible/habilitado no encontrado: {selector}");
    }
    fn fill(&self, selector: &str, value: &str) {
        let id = self.wait(selector);
        self.call("POST", &format!("/element/{id}/clear"), Some(json!({})));
        self.call(
            "POST",
            &format!("/element/{id}/value"),
            Some(json!({"text":value})),
        );
    }
    fn click(&self, selector: &str) {
        let id = self.wait(selector);
        self.call("POST", &format!("/element/{id}/click"), Some(json!({})));
    }
    fn text(&self, selector: &str) -> String {
        let id = self.wait(selector);
        self.call("GET", &format!("/element/{id}/text"), None)
            .as_str()
            .unwrap()
            .into()
    }
    fn login(&self, email: &str, password: &str) {
        self.navigate("/login");
        self.wait("#auth-submit:not(:disabled)");
        self.fill("#email", email);
        self.fill("#password", password);
        self.click("#auth-submit");
        self.wait("#logout:not(:disabled)");
        self.wait("main[aria-busy='false']");
    }
    fn screenshot(&self, name: &str) {
        let data = self
            .call("GET", "/screenshot", None)
            .as_str()
            .unwrap()
            .to_owned();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-results");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(name), STANDARD.decode(data).unwrap()).unwrap();
    }
}
impl Drop for Driver {
    fn drop(&mut self) {
        let _ = support::request(
            &format!("http://127.0.0.1:9515/session/{}", self.id),
            "DELETE",
            &[],
            None,
        );
    }
}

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
