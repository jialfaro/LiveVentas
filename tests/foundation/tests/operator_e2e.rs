#[allow(dead_code)]
#[path = "support/driver.rs"]
mod driver;
#[path = "support/operator_mfa.rs"]
mod operator_mfa;
mod support;

use driver::Driver;
use serde_json::json;
use support::{Browser, ORIGIN};
use uuid::Uuid;

#[test]
fn admin_requires_totp_and_activates_an_audited_plan_in_chrome() {
    let mut shop_owner = Browser::default();
    support::signup(&mut shop_owner);
    let shop = support::request(
        &format!("{ORIGIN}/v1/tenants"),
        "POST",
        &[
            ("Origin", ORIGIN.into()),
            ("Content-Type", "application/json".into()),
            ("X-CSRF-Token", shop_owner.csrf.clone()),
            ("Idempotency-Key", Uuid::new_v4().to_string()),
            (
                "Cookie",
                shop_owner
                    .cookies
                    .iter()
                    .map(|(name, value)| format!("{name}={value}"))
                    .collect::<Vec<_>>()
                    .join("; "),
            ),
        ],
        Some(&json!({"name":"Tienda demo administración"})),
    );
    assert_eq!(shop.status, 201);
    let shop_id = shop.body["id"].as_str().unwrap();
    let mut operator = Browser::default();
    let (email, password, id) = support::signup(&mut operator);
    let totp = operator_mfa::Totp::enroll(&operator);
    support::fixture_operator(id, Some(totp.id));
    for mobile in [false, true] {
        let driver = Driver::new(mobile);
        driver.navigate("/admin");
        driver.fill("#admin-email", &email);
        driver.fill("#admin-password", &password);
        driver.click("#admin-login");
        driver.wait("#admin-totp");
        assert!(driver.elements("#admin-shops").is_empty());
        driver.fill("#admin-totp", &totp.code());
        driver.click("#admin-verify");
        driver.wait("#admin-shops");
        let shop_button = format!("[data-shop='{shop_id}'] button");
        for _ in 0..30 {
            if !driver.elements(&shop_button).is_empty() {
                break;
            }
            driver.click("#admin-more-shops");
            driver.wait("main[aria-busy='false']");
        }
        driver.click(&shop_button);
        driver.wait("#admin-subscription");
        if !mobile {
            driver.click("#admin-paid");
            driver.click("#admin-activate");
        }
        assert!(driver
            .text("#admin-history li:first-child strong")
            .contains("PRO"));
        assert!(driver
            .text("#admin-history li:first-child")
            .contains(&id.to_string()));
        driver.click("#admin-logout");
        driver.wait("#admin-email");
        assert!(driver.elements("#admin-shops").is_empty());
        driver.assert_no_runtime_errors();
    }
    support::fixture_operator(id, None);
}
