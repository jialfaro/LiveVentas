#[path = "support/operator_mfa.rs"]
mod operator_mfa;
mod support;

use liveventas_contracts::operator::{
    OperatorTenantList, SubscriptionPeriodList, SubscriptionPeriodResponse,
};
use serde_json::{json, Value};
use support::{Browser, Reply, ORIGIN};
use uuid::Uuid;

fn send(browser: &Browser, method: &str, path: &str, key: Uuid, body: Option<&Value>) -> Reply {
    support::request(
        &format!("{ORIGIN}{path}"),
        method,
        &[
            ("Content-Type", "application/json".into()),
            ("Origin", ORIGIN.into()),
            ("X-CSRF-Token", browser.csrf.clone()),
            ("Idempotency-Key", key.to_string()),
            ("X-Role", "OPERATOR".into()),
            (
                "Cookie",
                browser
                    .cookies
                    .iter()
                    .map(|(name, value)| format!("{name}={value}"))
                    .collect::<Vec<_>>()
                    .join("; "),
            ),
        ],
        body,
    )
}

fn error(reply: Reply, status: u16, code: &str) {
    assert_eq!(reply.status, status, "{}", reply.body["code"]);
    assert_eq!(reply.body["code"], code);
}

#[test]
fn operator_checks_roles_audits_activation_and_revokes_https_access() {
    let mut owner = Browser::default();
    let mut seller = Browser::default();
    let mut operator = Browser::default();
    support::signup(&mut owner);
    let (_, _, seller_id) = support::signup(&mut seller);
    let (operator_email, operator_password, operator_id) = support::signup(&mut operator);
    let factor = operator_mfa::Totp::enroll(&operator);
    let password = json!({"email":operator_email,"password":operator_password});
    assert_eq!(
        operator
            .call("POST", "/v1/auth/login", Some(password))
            .status,
        200
    );
    let shop = send(
        &owner,
        "POST",
        "/v1/tenants",
        Uuid::new_v4(),
        Some(&json!({"name":"Tienda operador"})),
    );
    assert_eq!(shop.status, 201);
    let shop_id = shop.body["id"].as_str().unwrap();
    let commerce = format!("/v1/tenants/{shop_id}");
    let path = format!("/v1/operator/tenants/{shop_id}/subscriptions");
    let list = "/v1/operator/tenants";
    let pro = json!({"plan_code":"PRO","external_payment_verified":true});
    let business = json!({"plan_code":"BUSINESS","external_payment_verified":true});
    let key = Uuid::new_v4();
    error(
        Browser::default().call("GET", list, None),
        401,
        "UNAUTHENTICATED",
    );
    error(send(&owner, "GET", list, key, None), 403, "FORBIDDEN");
    error(
        send(&owner, "POST", &path, key, Some(&pro)),
        403,
        "FORBIDDEN",
    );
    error(send(&operator, "GET", &path, key, None), 403, "FORBIDDEN");
    support::fixture_operator(operator_id, Some(factor.id));
    let pre_mfa = operator.call("GET", "/v1/operator/session", None);
    assert_eq!(pre_mfa.status, 200);
    assert_eq!(pre_mfa.body["mfa_verified"], false);
    error(send(&operator, "GET", list, key, None), 403, "MFA_REQUIRED");
    error(
        send(&operator, "POST", &path, key, Some(&pro)),
        403,
        "MFA_REQUIRED",
    );
    let valid = factor.code();
    let wrong = if valid == "000000" {
        "111111"
    } else {
        "000000"
    };
    error(
        operator.call("POST", "/v1/operator/mfa", Some(json!({"code":wrong}))),
        422,
        "VALIDATION_FAILED",
    );
    error(
        operator.custom(
            "POST",
            "/v1/operator/mfa",
            Some(json!({"code":valid})),
            false,
            Some(ORIGIN),
        ),
        403,
        "CSRF_REJECTED",
    );
    let verified = operator.call(
        "POST",
        "/v1/operator/mfa",
        Some(json!({"code":factor.code()})),
    );
    assert_eq!(verified.status, 200, "{}", verified.body["code"]);
    assert!(verified
        .headers
        .to_ascii_lowercase()
        .lines()
        .any(|line| line.starts_with("set-cookie: __host-lv_operator=")
            && ["httponly", "secure", "samesite=strict", "max-age=900"]
                .iter()
                .all(|flag| line.contains(flag))));
    assert_eq!(
        operator.call("GET", "/v1/operator/session", None).body["mfa_verified"],
        true
    );
    let mut missing_proof = operator.clone();
    missing_proof.cookies.remove("__Host-lv_operator");
    error(
        send(&missing_proof, "GET", list, key, None),
        403,
        "MFA_REQUIRED",
    );
    error(operator.call("GET", &commerce, None), 404, "NOT_FOUND");
    error(
        operator.call(
            "GET",
            &format!("/v1/operator/tenants/{}/subscriptions", Uuid::new_v4()),
            None,
        ),
        404,
        "NOT_FOUND",
    );
    error(
        operator.custom("POST", &path, Some(pro.clone()), false, Some(ORIGIN)),
        403,
        "CSRF_REJECTED",
    );
    error(
        send(
            &operator,
            "POST",
            &path,
            key,
            Some(&json!({"plan_code":"PRO","external_payment_verified":false})),
        ),
        422,
        "VALIDATION_FAILED",
    );
    error(
        send(
            &operator,
            "POST",
            &path,
            key,
            Some(
                &json!({"plan_code":"PRO","external_payment_verified":true,"operator_id":seller_id}),
            ),
        ),
        400,
        "INVALID_REQUEST",
    );

    let start = std::sync::Barrier::new(2);
    let submit = || {
        start.wait();
        send(&operator, "POST", &path, key, Some(&pro))
    };
    let (first, replay) = std::thread::scope(|scope| {
        let concurrent = scope.spawn(submit);
        (submit(), concurrent.join().unwrap())
    });
    assert_eq!(first.status, 201, "{}", first.body["code"]);
    assert_eq!(replay.status, 201);
    assert_eq!(first.body, replay.body);
    let first: SubscriptionPeriodResponse = serde_json::from_value(first.body).unwrap();
    assert_eq!(first.operator_id, Some(operator_id));
    assert!(first.request_id.is_some());
    assert!(first.starts_at < first.ends_at);
    error(
        send(&operator, "POST", &path, key, Some(&business)),
        409,
        "CONFLICT",
    );

    assert_eq!(
        send(
            &owner,
            "POST",
            &format!("{commerce}/memberships"),
            Uuid::new_v4(),
            Some(&json!({"user_id":seller_id}))
        )
        .status,
        201
    );
    error(send(&seller, "GET", &path, key, None), 403, "FORBIDDEN");
    error(
        send(&seller, "POST", &path, key, Some(&pro)),
        403,
        "FORBIDDEN",
    );
    let response = send(&operator, "POST", &path, Uuid::new_v4(), Some(&business));
    assert_eq!(response.status, 201);
    let second: SubscriptionPeriodResponse = serde_json::from_value(response.body).unwrap();
    assert_eq!(second.plan_code, "BUSINESS");
    assert_eq!(second.operator_id, Some(operator_id));
    let usage = owner.call(
        "GET",
        &format!("{commerce}/subscription?include=usage"),
        None,
    );
    assert_eq!(usage.body["plan_code"], "BUSINESS");

    let page = operator.call("GET", &format!("{path}?limit=1"), None);
    assert_eq!(page.status, 200);
    let page: SubscriptionPeriodList = serde_json::from_value(page.body).unwrap();
    assert_eq!(page.items, vec![second]);
    let next = operator.call(
        "GET",
        &format!("{path}?limit=1&cursor={}", page.next_cursor.unwrap()),
        None,
    );
    assert_eq!(next.status, 200);
    let next: SubscriptionPeriodList = serde_json::from_value(next.body).unwrap();
    assert_eq!(next.items, vec![first]);
    assert!(next.next_cursor.is_none());
    let shop_uuid = Uuid::parse_str(shop_id).unwrap();
    let mut reply = operator.call("GET", &format!("{list}?limit=1"), None);
    let mut previous = Uuid::nil();
    let mut found = false;
    loop {
        assert_eq!(reply.status, 200, "{}", reply.body["code"]);
        let page: OperatorTenantList = serde_json::from_value(reply.body).unwrap();
        for shop in page.items {
            assert!(shop.usage.tenant_id > previous);
            previous = shop.usage.tenant_id;
            if previous == shop_uuid {
                assert_eq!(shop.usage.plan_code, "BUSINESS");
                assert_eq!(shop.usage.members.used, 2);
                found = true;
            }
        }
        let Some(cursor) = page.next_cursor else {
            break;
        };
        reply = operator.call("GET", &format!("{list}?limit=50&cursor={cursor}"), None);
    }
    assert!(found);

    support::fixture_operator(operator_id, None);
    error(send(&operator, "GET", list, key, None), 403, "FORBIDDEN");
    error(send(&operator, "GET", &path, key, None), 403, "FORBIDDEN");
    error(
        send(&operator, "POST", &path, key, Some(&pro)),
        403,
        "FORBIDDEN",
    );
    support::fixture_operator(operator_id, Some(factor.id));
    error(send(&operator, "GET", list, key, None), 403, "MFA_REQUIRED");
    assert_eq!(operator.call("POST", "/v1/auth/logout", None).status, 200);
    assert!(!operator.cookies.contains_key("__Host-lv_operator"));
    support::fixture_operator(operator_id, None);
}
