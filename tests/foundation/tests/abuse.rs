mod support;
#[test]
fn auth_binding_limits_repeated_mutations() {
    let mut browser = support::Browser::default();
    browser.bootstrap();
    let mut limited = false;
    for _ in 0..65 {
        let reply = browser.call("POST", "/v1/auth/confirm", Some(serde_json::json!({})));
        if reply.status == 429 {
            assert_eq!(reply.body["code"], "RATE_LIMITED");
            limited = true;
            break;
        }
        assert_eq!(reply.status, 400);
    }
    assert!(
        limited,
        "El binding de límite local debe rechazar el exceso"
    );
}
