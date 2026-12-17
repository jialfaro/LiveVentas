mod support;
use serde_json::{json, Value};
use support::{Browser, Reply, ORIGIN};
use uuid::Uuid;

fn post(browser: &Browser, path: &str, payload: Value, key: Uuid) -> Reply {
    support::request(
        &format!("{ORIGIN}{path}"),
        "POST",
        &[
            ("Content-Type", "application/json".into()),
            ("Origin", ORIGIN.into()),
            ("X-CSRF-Token", browser.csrf.clone()),
            ("Idempotency-Key", key.to_string()),
            (
                "Cookie",
                browser
                    .cookies
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join("; "),
            ),
        ],
        Some(&payload),
    )
}

fn assert_error(reply: Reply, status: u16, code: &str) {
    assert_eq!(reply.status, status);
    assert_eq!(reply.body["code"], code);
}

#[test]
fn member_can_start_list_and_close_a_live_without_cross_tenant_access() {
    let mut owner = Browser::default();
    let mut member = Browser::default();
    support::signup(&mut owner);
    let (_, _, seller) = support::signup(&mut member);
    let shop = post(
        &owner,
        "/v1/tenants",
        json!({"name":"Tienda de transmisión"}),
        Uuid::new_v4(),
    );
    assert_eq!(shop.status, 201);
    let tenant: Uuid = serde_json::from_value(shop.body["id"].clone()).unwrap();
    let live = format!("/v1/tenants/{tenant}/live-sessions");
    let payload = json!({"channel":"TIKTOK","label":"  Live de prueba  "});

    assert_error(
        Browser::default().call("GET", &live, None),
        401,
        "UNAUTHENTICATED",
    );
    assert_error(member.call("GET", &live, None), 404, "NOT_FOUND");
    assert_error(
        owner.custom("POST", &live, Some(payload.clone()), false, Some(ORIGIN)),
        403,
        "CSRF_REJECTED",
    );
    assert_error(
        post(
            &owner,
            &live,
            json!({"channel":"MANUAL","label":"Canal inválido"}),
            Uuid::new_v4(),
        ),
        422,
        "VALIDATION_FAILED",
    );
    assert_error(
        post(
            &owner,
            &live,
            json!({"channel":"TIKTOK","label":"Alias","started_by":seller}),
            Uuid::new_v4(),
        ),
        400,
        "INVALID_REQUEST",
    );
    assert_error(
        owner.call("GET", &format!("{live}?open=1"), None),
        400,
        "INVALID_REQUEST",
    );

    let key = Uuid::new_v4();
    let original = post(&owner, &live, payload.clone(), key);
    assert_eq!(original.status, 201);
    assert_eq!(original.body["label"], "Live de prueba");
    assert!(original.body["closed_at"].is_null());
    let close = format!("{live}/{}/close", original.body["id"].as_str().unwrap());
    assert_error(
        post(&member, &close, json!({}), Uuid::new_v4()),
        404,
        "NOT_FOUND",
    );
    let method = owner.call("DELETE", &close, None);
    assert!(method
        .headers
        .to_ascii_lowercase()
        .lines()
        .any(|line| line.trim() == "allow: post"));
    assert_error(method, 405, "METHOD_NOT_ALLOWED");

    support::fixture_plan(tenant);
    assert_eq!(
        post(
            &owner,
            &format!("/v1/tenants/{tenant}/memberships"),
            json!({"user_id":seller}),
            Uuid::new_v4()
        )
        .status,
        201
    );
    let second = post(
        &member,
        &live,
        json!({"channel":"INSTAGRAM","label":"Segunda transmisión"}),
        Uuid::new_v4(),
    );
    assert_eq!(second.status, 201);
    assert_eq!(second.body["started_by"], json!(seller));
    let page = member.call("GET", &format!("{live}?limit=1&open=true"), None);
    assert_eq!(page.status, 200);
    let cursor = page.body["next_cursor"].as_str().unwrap();
    let tail = member.call(
        "GET",
        &format!("{live}?limit=1&open=true&cursor={cursor}"),
        None,
    );
    assert_eq!(tail.status, 200);
    assert_ne!(page.body["items"][0]["id"], tail.body["items"][0]["id"]);
    assert!(tail.body["next_cursor"].is_null());

    let close_key = Uuid::new_v4();
    let closed = post(&member, &close, json!({}), close_key);
    assert_eq!(closed.status, 200);
    assert_eq!(closed.body["closed_by"], json!(seller));
    assert!(closed.body["closed_at"].as_str().unwrap().ends_with('Z'));
    let replay = post(&member, &close, json!({}), close_key);
    assert_eq!(replay.status, 200);
    assert_eq!(replay.body, closed.body);
    assert_eq!(post(&owner, &live, payload, key).body, original.body);
    assert_error(
        post(&member, &close, json!({}), Uuid::new_v4()),
        409,
        "CONFLICT",
    );

    let closed_list = owner.call("GET", &format!("{live}?open=false"), None);
    assert_eq!(closed_list.status, 200);
    assert_eq!(closed_list.body["items"], json!([closed.body]));
    support::fixture_deactivate(tenant, seller);
    assert_error(
        post(&member, &close, json!({}), close_key),
        404,
        "NOT_FOUND",
    );
    member.call("POST", "/v1/auth/logout", None);
    owner.call("POST", "/v1/auth/logout", None);
}
