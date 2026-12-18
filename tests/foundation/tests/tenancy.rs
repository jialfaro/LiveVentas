mod support;
use serde_json::json;
use support::{Browser, ORIGIN};

#[test]
fn tenant_creation_is_atomic_idempotent_and_isolated() {
    let mut a = Browser::default();
    let mut b = Browser::default();
    support::signup(&mut a);
    let (_, _, user_b) = support::signup(&mut b);
    let list = a.call("GET", "/v1/tenants", None);
    assert_eq!(list.status, 200);
    assert_eq!(list.body["items"].as_array().unwrap().len(), 0);
    assert_eq!(
        Browser::default().call("GET", "/v1/tenants", None).status,
        401
    );
    assert_eq!(
        a.call("POST", "/v1/tenants", Some(json!({"name":"Mi tienda"})))
            .status,
        400
    );
    let key = uuid::Uuid::new_v4();
    let mut replies = Vec::new();
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..2)
            .map(|_| {
                let tab = a.clone();
                scope.spawn(move || create(&tab, key, json!({"name":"  Mi tienda  "})))
            })
            .collect();
        for handle in handles {
            replies.push(handle.join().unwrap());
        }
    });
    for reply in &replies {
        assert_eq!(reply.status, 201);
    }
    assert_eq!(replies[0].body, replies[1].body);
    let id = replies[0].body["id"].as_str().unwrap();
    assert_eq!(create(&a, key, json!({"name":"Otra tienda"})).status, 409);
    assert_eq!(
        create(
            &a,
            uuid::Uuid::new_v4(),
            json!({"name":"Trampa", "role":"OWNER", "plan":"PRO"})
        )
        .status,
        400
    );
    assert_eq!(
        create(&a, uuid::Uuid::new_v4(), json!({"name":"   "})).status,
        422
    );
    assert_eq!(
        a.call("GET", &format!("/v1/tenants/{id}"), None).status,
        200
    );
    assert_eq!(
        b.call("GET", &format!("/v1/tenants/{id}"), None).status,
        404
    );
    assert_eq!(
        b.call("GET", &format!("/v1/tenants/{id}/subscription"), None)
            .status,
        404
    );
    let sub = a.call("GET", &format!("/v1/tenants/{id}/subscription"), None);
    assert_eq!(sub.status, 200);
    assert_eq!(sub.body["plan_code"], "FREE");
    assert_eq!(sub.body["active_members"], 1);
    assert_eq!(sub.body["max_members"], 1);
    assert!(sub.body.get("orders").is_none());
    let usage = format!("/v1/tenants/{id}/subscription?include=usage");
    let snapshot = a.call("GET", &usage, None);
    assert_eq!(snapshot.status, 200);
    assert_eq!(
        snapshot.body["variants"],
        json!({"used":0,"limit":20,"remaining":20})
    );
    assert_eq!(
        snapshot.body["orders"],
        json!({"used":0,"limit":30,"remaining":30})
    );
    assert_eq!(
        snapshot.body["members"],
        json!({"used":1,"limit":1,"remaining":0})
    );
    assert_eq!(b.call("GET", &usage, None).status, 404);
    assert_eq!(
        a.call("GET", &format!("{usage}&include=usage"), None)
            .status,
        400
    );
    let headers = [
        ("Origin", ORIGIN.into()),
        ("Content-Type", "application/json".into()),
        ("X-CSRF-Token", a.csrf.clone()),
        (
            "Cookie",
            a.cookies
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("; "),
        ),
        ("Idempotency-Key", uuid::Uuid::new_v4().to_string()),
    ];
    let seller = support::request(
        &format!("{ORIGIN}/v1/tenants/{id}/memberships"),
        "POST",
        &headers,
        Some(&json!({"user_id":user_b})),
    );
    assert_eq!(seller.status, 409);
    assert_eq!(seller.body["code"], "CAPACITY_EXCEEDED");
    support::fixture_plan(uuid::Uuid::parse_str(id).unwrap());
    let seller = support::request(
        &format!("{ORIGIN}/v1/tenants/{id}/memberships"),
        "POST",
        &headers,
        Some(&json!({"user_id":user_b})),
    );
    assert_eq!(seller.status, 201);
    assert_eq!(seller.body["role"], "SELLER");
    assert_eq!(
        support::request(
            &format!("{ORIGIN}/v1/tenants/{id}/memberships"),
            "POST",
            &headers,
            Some(&json!({"user_id":user_b}))
        )
        .status,
        201
    );
    assert_eq!(
        support::request(
            &format!("{ORIGIN}/v1/tenants/{id}/memberships"),
            "POST",
            &headers,
            Some(&json!({"user_id":uuid::Uuid::new_v4()}))
        )
        .status,
        409
    );
    assert_eq!(
        b.call("GET", &format!("/v1/tenants/{id}"), None).body["role"],
        "SELLER"
    );
    let seller_usage = b.call("GET", &usage, None);
    assert_eq!(seller_usage.status, 200);
    assert_eq!(
        seller_usage.body["members"],
        json!({"used":2,"limit":2,"remaining":0})
    );
    let headers_b = [
        ("Origin", ORIGIN.into()),
        ("Content-Type", "application/json".into()),
        ("X-CSRF-Token", b.csrf.clone()),
        (
            "Cookie",
            b.cookies
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("; "),
        ),
        ("Idempotency-Key", uuid::Uuid::new_v4().to_string()),
    ];
    assert_eq!(
        support::request(
            &format!("{ORIGIN}/v1/tenants/{id}/memberships"),
            "POST",
            &headers_b,
            Some(&json!({"user_id":user_b}))
        )
        .status,
        403
    );
    assert_eq!(
        b.call(
            "POST",
            &format!("/v1/tenants/{id}/subscription"),
            Some(json!({"plan_code":"PRO"}))
        )
        .status,
        405
    );
    assert_eq!(
        a.custom(
            "POST",
            "/v1/tenants",
            Some(json!({"name":"CSRF"})),
            false,
            Some(ORIGIN)
        )
        .status,
        403
    );
    let other = create(&a, uuid::Uuid::new_v4(), json!({"name":"Segunda tienda"}));
    assert_eq!(other.status, 201);
    let other_id: uuid::Uuid = serde_json::from_value(other.body["id"].clone()).unwrap();
    let subscription_path = format!("/v1/tenants/{other_id}/subscription");
    let usage_path = format!("{subscription_path}?include=usage");
    support::fixture_subscription_period(other_id, false);
    let active = a.call("GET", &usage_path, None);
    assert_eq!(active.status, 200);
    assert_eq!(active.body["plan_code"], "PRO");
    assert_eq!(active.body["orders"]["limit"], 1000);
    support::fixture_subscription_period(other_id, true);
    let expired = a.call("GET", &usage_path, None);
    assert_eq!(expired.status, 200);
    assert_eq!(expired.body["plan_code"], "FREE");
    assert_eq!(expired.body["orders"]["limit"], 30);
    assert_eq!(
        a.call("GET", &subscription_path, None).body["plan_code"],
        "FREE"
    );
    assert_eq!(b.call("GET", &usage_path, None).status, 404);
    assert_eq!(a.call("GET", "/v1/tenants?limit=0", None).status, 400);
    assert_eq!(
        a.call("GET", "/v1/tenants?cursor=invalid", None).status,
        400
    );
    assert_eq!(
        a.call("GET", "/v1/tenants?limit=1", None).body["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let first = a.call("GET", "/v1/tenants?limit=1", None);
    let cursor = first.body["next_cursor"].as_str().unwrap();
    let second = a.call("GET", &format!("/v1/tenants?limit=1&cursor={cursor}"), None);
    assert_eq!(second.status, 200);
    assert_ne!(first.body["items"][0]["id"], second.body["items"][0]["id"]);
    assert!(second.body["next_cursor"].is_null());
    support::fixture_deactivate(uuid::Uuid::parse_str(id).unwrap(), user_b);
    assert_eq!(b.call("GET", &usage, None).status, 404);
    assert_eq!(
        b.call("GET", &format!("/v1/tenants/{id}"), None).status,
        404
    );
    assert_eq!(
        b.call("GET", &format!("/v1/tenants/{id}/subscription"), None)
            .status,
        404
    );
    assert_eq!(
        b.call("GET", "/v1/tenants", None).body["items"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    a.call("POST", "/v1/auth/logout", None);
    b.call("POST", "/v1/auth/logout", None);
}

fn create(browser: &Browser, key: uuid::Uuid, body: serde_json::Value) -> support::Reply {
    let headers = [
        ("Origin", ORIGIN.into()),
        ("Content-Type", "application/json".into()),
        ("X-CSRF-Token", browser.csrf.clone()),
        (
            "Cookie",
            browser
                .cookies
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("; "),
        ),
        ("Idempotency-Key", key.to_string()),
    ];
    support::request(
        &format!("{ORIGIN}/v1/tenants"),
        "POST",
        &headers,
        Some(&body),
    )
}
