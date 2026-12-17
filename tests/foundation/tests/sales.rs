mod support;

use serde_json::{json, Value};
use support::{Browser, Reply, ORIGIN};
use uuid::Uuid;

fn post(browser: &Browser, path: &str, value: Value, key: Uuid) -> Reply {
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
        Some(&value),
    )
}
fn create(browser: &Browser, path: &str, body: Value) -> Reply {
    post(browser, path, body, Uuid::new_v4())
}
fn id(reply: &Reply) -> Uuid {
    assert_eq!(reply.status, 201);
    serde_json::from_value(reply.body["id"].clone()).unwrap()
}
fn error(reply: Reply, status: u16, code: &str) {
    assert_eq!(reply.status, status);
    assert_eq!(reply.body["code"], code);
}
fn shop(browser: &Browser) -> String {
    format!(
        "/v1/tenants/{}",
        id(&create(
            browser,
            "/v1/tenants",
            json!({"name":"Tienda checkout"})
        ))
    )
}
fn sku(browser: &Browser, root: &str, name: &str, stock: i64) -> Uuid {
    let variant = id(&create(
        browser,
        &format!("{root}/products"),
        json!({"name":"Polo sintético","variant":{
            "sku":name,"size":"M","color":"Azul","price_minor":4990,
        }}),
    ));
    assert_eq!(
        create(
            browser,
            &format!("{root}/variants/{variant}/adjustments"),
            json!({
                "delta_on_hand":stock,"reason":"Stock sintético",
            })
        )
        .status,
        201
    );
    variant
}
fn customer(browser: &Browser, root: &str) -> Uuid {
    id(&create(
        browser,
        &format!("{root}/customers"),
        json!({"handle":"comprador-sintetico","channel":"MANUAL"}),
    ))
}
fn payload(customer: Uuid, variant: Uuid, qty: i64) -> Value {
    json!({"customer_id":customer,"items":[{"variant_id":variant,"qty":qty}]})
}

#[test]
fn checkout_is_confirmed_priced_idempotent_and_scoped_over_https() {
    let mut owner = Browser::default();
    let mut seller = Browser::default();
    support::signup(&mut owner);
    let (_, _, seller_id) = support::signup(&mut seller);
    let root = shop(&owner);
    let orders = format!("{root}/orders");
    let buyer = customer(&owner, &root);
    let regular = sku(&owner, &root, "REGULAR", 4);
    let last = sku(&owner, &root, "ULTIMA", 1);
    let request = payload(buyer, regular, 2);
    error(
        Browser::default().call("GET", &orders, None),
        401,
        "UNAUTHENTICATED",
    );
    error(seller.call("GET", &orders, None), 404, "NOT_FOUND");
    error(create(&seller, &orders, request.clone()), 404, "NOT_FOUND");
    error(
        owner.custom("POST", &orders, Some(request.clone()), false, Some(ORIGIN)),
        403,
        "CSRF_REJECTED",
    );
    error(
        owner.call("POST", &orders, Some(request.clone())),
        400,
        "INVALID_REQUEST",
    );
    let mut invalid = request.clone();
    invalid["items"][0]["unit_price_minor"] = json!(1);
    error(create(&owner, &orders, invalid), 400, "INVALID_REQUEST");
    error(
        create(&owner, &orders, payload(buyer, regular, 0)),
        422,
        "VALIDATION_FAILED",
    );

    let key = Uuid::new_v4();
    let response = post(&owner, &orders, request.clone(), key);
    assert_eq!(response.status, 201);
    assert_eq!(response.body["order"]["commercial_status"], "CONFIRMED");
    assert_eq!(response.body["order"]["fulfillment_status"], "PENDING");
    assert_eq!(response.body["order"]["total_minor"], 9980);
    assert_eq!(response.body["order"]["balance_minor"], 9980);
    assert_eq!(response.body["items"][0]["unit_price_minor"], 4990);
    let order = response.body["order"]["id"].as_str().unwrap();
    assert_eq!(post(&owner, &orders, request, key).body, response.body);
    error(
        post(&owner, &orders, payload(buyer, regular, 1), key),
        409,
        "CONFLICT",
    );
    let elsewhere = shop(&seller);
    error(
        seller.call("GET", &format!("{elsewhere}/orders/{order}"), None),
        404,
        "NOT_FOUND",
    );
    let tenant = root.rsplit('/').next().unwrap().parse().unwrap();
    support::fixture_plan(tenant);
    assert_eq!(
        create(
            &owner,
            &format!("{root}/memberships"),
            json!({"user_id":seller_id})
        )
        .status,
        201
    );
    assert_eq!(
        seller.call("GET", &format!("{orders}/{order}"), None).body,
        response.body
    );
    let (left, right) = std::thread::scope(|scope| {
        let left = scope.spawn(|| create(&owner, &orders, payload(buyer, last, 1)));
        let right = scope.spawn(|| create(&seller, &orders, payload(buyer, last, 1)));
        (left.join().unwrap(), right.join().unwrap())
    });
    let mut statuses = [left.status, right.status];
    statuses.sort_unstable();
    assert_eq!(statuses, [201, 409]);
    let first = owner.call("GET", &format!("{orders}?limit=1"), None);
    assert_eq!(first.status, 200);
    assert_eq!(first.body["quota"]["used"], 2);
    let cursor = first.body["next_cursor"].as_str().unwrap();
    let next = owner.call("GET", &format!("{orders}?limit=1&cursor={cursor}"), None);
    assert_eq!(next.status, 200);
    assert_ne!(first.body["items"][0]["id"], next.body["items"][0]["id"]);
    assert!(next.body["next_cursor"].is_null());
    let inventory = owner.call("GET", &format!("{root}/variants?q=ULTIMA"), None);
    assert_eq!(inventory.body["items"][0]["on_hand"], 0);
    support::fixture_deactivate(tenant, seller_id);
    error(seller.call("GET", &orders, None), 404, "NOT_FOUND");
    seller.call("POST", "/v1/auth/logout", None);
    owner.call("POST", "/v1/auth/logout", None);
}

#[test]
fn free_monthly_quota_rejects_order_31_without_consuming_stock() {
    let mut owner = Browser::default();
    support::signup(&mut owner);
    let root = shop(&owner);
    let orders = format!("{root}/orders");
    let variant = sku(&owner, &root, "CUPO", 31);
    let buyer = customer(&owner, &root);
    for _ in 0..30 {
        assert_eq!(
            create(&owner, &orders, payload(buyer, variant, 1)).status,
            201
        );
    }
    error(
        create(&owner, &orders, payload(buyer, variant, 1)),
        409,
        "CAPACITY_EXCEEDED",
    );
    let list = owner.call("GET", &orders, None);
    assert_eq!(list.status, 200);
    assert_eq!(list.body["quota"]["used"], 30);
    assert_eq!(list.body["quota"]["max_orders"], 30);
    assert!(list.body["quota"]["month_start"]
        .as_str()
        .unwrap()
        .ends_with("-01"));
    let result = owner.call("GET", &format!("{root}/variants?q=CUPO"), None);
    assert_eq!(result.body["items"][0]["on_hand"], 1);
    owner.call("POST", "/v1/auth/logout", None);
}
