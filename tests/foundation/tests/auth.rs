mod support;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use hmac::{KeyInit, Mac};
use serde_json::json;
use support::Browser;

#[test]
fn real_auth_https_csrf_rotation_concurrency_and_logout() {
    let mut browser = Browser::default();
    browser.bootstrap();
    for path in ["signup", "login", "confirm", "refresh", "logout"] {
        assert_eq!(
            browser
                .custom(
                    "POST",
                    &format!("/v1/auth/{path}"),
                    Some(json!({})),
                    false,
                    Some(support::ORIGIN)
                )
                .status,
            403
        );
        assert_eq!(
            browser
                .custom(
                    "POST",
                    &format!("/v1/auth/{path}"),
                    Some(json!({})),
                    true,
                    Some("https://evil.test")
                )
                .status,
            403
        );
    }
    let old_csrf = browser.csrf.clone();
    let (email, password, _) = support::signup(&mut browser);
    assert_ne!(old_csrf, browser.csrf);
    let session = browser.call("GET", "/v1/auth/session", None);
    assert_eq!(session.status, 200);
    assert_eq!(session.body["authenticated"], true);
    for key in ["access_token", "refresh_token", "password", "email"] {
        assert!(session.body.get(key).is_none());
    }
    for header in session
        .headers
        .lines()
        .filter(|h| h.to_ascii_lowercase().starts_with("set-cookie:"))
    {
        assert!(
            header.contains("Secure")
                && header.contains("HttpOnly")
                && header.contains("SameSite=Strict")
        );
    }
    let original_refresh = browser.cookies["__Host-lv_refresh"].clone();
    let handles: Vec<_> = (0..2)
        .map(|_| {
            let mut tab = browser.clone();
            std::thread::spawn(move || {
                let reply = tab.call("POST", "/v1/auth/refresh", None);
                assert_eq!(reply.status, 200);
                tab
            })
        })
        .collect();
    for handle in handles {
        let mut tab = handle.join().unwrap();
        assert!(
            original_refresh != tab.cookies["__Host-lv_refresh"],
            "Refresh debe rotar; valores omitidos"
        );
        assert_eq!(tab.call("GET", "/v1/auth/session", None).status, 200);
        browser = tab;
    }
    let revoked = browser.clone();
    let logout = browser.call("POST", "/v1/auth/logout", None);
    assert_eq!(logout.status, 200);
    assert!(browser.cookies.is_empty());
    let mut revoked = revoked;
    assert_eq!(revoked.call("POST", "/v1/auth/refresh", None).status, 401);
    browser.bootstrap();
    assert_eq!(
        browser.call("GET", "/v1/auth/session", None).body["authenticated"],
        false
    );
    assert_eq!(
        browser
            .call(
                "POST",
                "/v1/auth/login",
                Some(json!({"email": email, "password": "wrong-password1"}))
            )
            .status,
        401
    );
    let login = browser.call(
        "POST",
        "/v1/auth/login",
        Some(json!({"email": email, "password": password})),
    );
    assert_eq!(login.status, 200);
    let mut count = 0;
    for header in login
        .headers
        .lines()
        .filter(|h| h.to_ascii_lowercase().starts_with("set-cookie:"))
    {
        assert!(header.len() < 4096);
        assert!(
            header.contains("Secure")
                && header.contains("HttpOnly")
                && header.contains("Path=/")
                && header.contains("SameSite=Strict")
        );
        count += 1;
    }
    assert_eq!(count, 3);
    // Claims de una sesión real; firma legacy HS256 solo del harness local.
    // Auth emite ES256: no reutilizar ese header con una firma HMAC inválida.
    let access = browser.cookies["__Host-lv_access"].clone();
    let parts: Vec<_> = access.split('.').collect();
    let signing_header =
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(&json!({"alg":"HS256","typ":"JWT"})).unwrap());
    let mut claims: serde_json::Value =
        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1]).unwrap()).unwrap();
    let secret = std::env::var("LIVEVENTAS_TEST_JWT_SECRET")
        .expect("Ejecutar cargo xtask test-auth; secreto solo en memoria del harness");
    let sign = |claims: &serde_json::Value| {
        let unsigned = format!(
            "{}.{}",
            signing_header,
            URL_SAFE_NO_PAD.encode(serde_json::to_vec(claims).unwrap())
        );
        let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(unsigned.as_bytes());
        format!(
            "{unsigned}.{}",
            URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
        )
    };
    let mut nonrenewable = browser.clone();
    nonrenewable
        .cookies
        .insert("__Host-lv_access".into(), sign(&claims));
    assert_eq!(
        nonrenewable.call("GET", "/v1/auth/session", None).status,
        200,
        "El control re-firmado vigente debe ser aceptado antes de probar exp pasado"
    );
    claims["exp"] = json!(1);
    let expired = sign(&claims);
    nonrenewable
        .cookies
        .insert("__Host-lv_access".into(), expired);
    nonrenewable.cookies.remove("__Host-lv_refresh");
    assert_eq!(
        nonrenewable.call("GET", "/v1/auth/session", None).status,
        401
    );
    assert_eq!(
        nonrenewable.call("POST", "/v1/auth/refresh", None).status,
        401
    );
    browser
        .cookies
        .insert("__Host-lv_access".into(), "fake.jwt.token".into());
    assert_eq!(browser.call("GET", "/v1/auth/session", None).status, 401);
    assert_eq!(browser.call("POST", "/v1/auth/refresh", None).status, 200);
    assert_eq!(browser.call("POST", "/v1/auth/logout", None).status, 200);
}
