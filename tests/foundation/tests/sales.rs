mod support;

use serde_json::{json, Value};
use support::{Browser, Reply, ORIGIN};
use uuid::Uuid;

fn post(browser: &Browser, path: &str, value: Value, key: Uuid) -> Reply {
    write(browser, "POST", path, value, key)
}

fn write(browser: &Browser, method: &str, path: &str, value: Value, key: Uuid) -> Reply {
    support::request(
        &format!("{ORIGIN}{path}"),
        method,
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
fn csv(browser: &Browser, path: &str) -> support::RawReply {
    let cookie = browser
        .cookies
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("; ");
    support::request_raw(
        &format!("{ORIGIN}{path}"),
        "GET",
        &[("Cookie", cookie)],
        None,
    )
}
fn header<'a>(headers: &'a str, name: &str) -> Option<&'a str> {
    headers
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find_map(|(key, value)| key.eq_ignore_ascii_case(name).then(|| value.trim()))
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
    stocked_variant(browser, root, name, stock, 4990)
}
fn stocked_variant(browser: &Browser, root: &str, name: &str, stock: i64, price: i64) -> Uuid {
    let variant = id(&create(
        browser,
        &format!("{root}/products"),
        json!({"name":"Polo sintético","variant":{
            "sku":name,"size":"M","color":"Azul","price_minor":price,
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
    let mut explicit_sale = request;
    explicit_sale["kind"] = json!("SALE");
    assert_eq!(
        post(&owner, &orders, explicit_sale, key).body,
        response.body
    );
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
    let export = format!("{orders}/export");
    let first = csv(&owner, &format!("{export}?limit=1"));
    assert_eq!(first.status, 200);
    let day = header(&first.headers, "X-Report-Day").unwrap();
    let cursor = header(&first.headers, "X-Next-Cursor").unwrap();
    error(
        owner.call("GET", &format!("{export}?cursor={cursor}"), None),
        400,
        "INVALID_REQUEST",
    );
    let second = csv(
        &seller,
        &format!("{export}?limit=1&day={day}&cursor={cursor}"),
    );
    assert_eq!(second.status, 200);
    assert_eq!(header(&second.headers, "X-Report-Day"), Some(day));
    assert_eq!(header(&second.headers, "X-Next-Cursor"), None);
    assert_eq!(first.body.lines().count(), 2);
    assert_eq!(second.body.lines().count(), 2);
    assert_ne!(first.body, second.body);
    support::fixture_deactivate(tenant, seller_id);
    error(seller.call("GET", &orders, None), 404, "NOT_FOUND");
    seller.call("POST", "/v1/auth/logout", None);
    owner.call("POST", "/v1/auth/logout", None);
}

#[test]
fn downgrade_preserves_order_operations_at_the_free_monthly_limit() {
    let mut owner = Browser::default();
    support::signup(&mut owner);
    let root = shop(&owner);
    let tenant = root.rsplit('/').next().unwrap().parse().unwrap();
    support::fixture_subscription_period(tenant, false);
    let orders = format!("{root}/orders");
    let variant = sku(&owner, &root, "CUPO", 31);
    let buyer = customer(&owner, &root);
    let sale = payload(buyer, variant, 1);
    let key = Uuid::new_v4();
    let sold = post(&owner, &orders, sale.clone(), key);
    assert_eq!(sold.status, 201);
    let sale_path = format!("{orders}/{}", sold.body["order"]["id"].as_str().unwrap());
    let reservation = |owner: &Browser| {
        let mut payload = payload(buyer, variant, 1);
        payload["kind"] = json!("RESERVATION");
        let held = create(owner, &orders, payload);
        assert_eq!(held.status, 201);
        format!("{orders}/{}", held.body["order"]["id"].as_str().unwrap())
    };
    let to_confirm = reservation(&owner);
    let to_cancel = reservation(&owner);
    for _ in 0..27 {
        assert_eq!(
            create(&owner, &orders, payload(buyer, variant, 1)).status,
            201
        );
    }
    support::fixture_subscription_period(tenant, true);
    let plan = owner.call("GET", &format!("{root}/subscription?include=usage"), None);
    assert_eq!(plan.body["plan_code"], "FREE");
    assert_eq!(
        plan.body["orders"],
        json!({"used":30,"limit":30,"remaining":0})
    );
    error(
        create(&owner, &orders, sale.clone()),
        409,
        "CAPACITY_EXCEEDED",
    );
    let result = owner.call("GET", &format!("{root}/variants?q=CUPO"), None);
    assert_eq!(result.body["items"][0]["on_hand"], 3);
    assert_eq!(result.body["items"][0]["reserved"], 2);

    assert_eq!(post(&owner, &orders, sale, key).body, sold.body);
    assert_eq!(owner.call("GET", &sale_path, None).status, 200);
    for path in [&sale_path, &to_confirm] {
        assert_eq!(
            create(
                &owner,
                &format!("{path}/payments"),
                json!({"method":"YAPE","amount_minor":4990})
            )
            .status,
            201
        );
    }
    for stage in ["PREPARING", "DELIVERED"] {
        assert_eq!(
            create(
                &owner,
                &format!("{sale_path}/fulfillment"),
                json!({"status":stage})
            )
            .status,
            200
        );
    }
    let confirmed = create(&owner, &format!("{to_confirm}/confirm"), json!({}));
    assert_eq!(confirmed.body["order"]["commercial_status"], "CONFIRMED");
    let cancelled = create(
        &owner,
        &format!("{to_cancel}/cancel"),
        json!({"reason":"Cancelación sintética al vencer el plan"}),
    );
    assert_eq!(cancelled.body["order"]["commercial_status"], "CANCELLED");
    assert_eq!(
        owner
            .call("GET", &format!("{to_cancel}?kind=RESERVATION"), None)
            .status,
        200
    );

    let exported = csv(&owner, &format!("{orders}/export?limit=50"));
    assert_eq!(exported.status, 200);
    assert!(exported
        .body
        .contains(sold.body["order"]["id"].as_str().unwrap()));
    assert!(exported
        .body
        .contains(confirmed.body["order"]["id"].as_str().unwrap()));
    assert!(!exported
        .body
        .contains(cancelled.body["order"]["id"].as_str().unwrap()));
    let list = owner.call("GET", &orders, None);
    assert_eq!(list.status, 200);
    assert_eq!(list.body["quota"]["used"], 30);
    assert_eq!(list.body["quota"]["max_orders"], 30);
    assert!(list.body["quota"]["month_start"]
        .as_str()
        .unwrap()
        .ends_with("-01"));
    let result = owner.call("GET", &format!("{root}/variants?q=CUPO"), None);
    assert_eq!(result.body["items"][0]["on_hand"], 2);
    assert_eq!(result.body["items"][0]["reserved"], 0);
    owner.call("POST", "/v1/auth/logout", None);
}

#[test]
fn manual_receipt_and_fulfillment_preserve_balance_and_history_over_https() {
    let mut owner = Browser::default();
    let mut seller = Browser::default();
    support::signup(&mut owner);
    let (_, _, seller_id) = support::signup(&mut seller);
    let root = shop(&owner);
    let orders = format!("{root}/orders");
    let buyer = id(&create(
        &owner,
        &format!("{root}/customers"),
        json!({"handle":"@comprador","channel":"MANUAL","contact":"solo-fixture"}),
    ));
    let item = sku(&owner, &root, "DESPACHO", 1);
    let sale_key = Uuid::new_v4();
    let request = payload(buyer, item, 1);
    let sale = post(&owner, &orders, request.clone(), sale_key);
    assert_eq!(sale.status, 201);
    let order = sale.body["order"]["id"].as_str().unwrap();
    let payments = format!("{orders}/{order}/payments");
    let fulfillment = format!("{orders}/{order}/fulfillment");
    let prepare = json!({"status":"PREPARING"});
    let first = json!({"method":"YAPE","amount_minor":1490,"reference":"  SINTETICA-01  "});
    error(seller.call("GET", &payments, None), 404, "NOT_FOUND");
    error(create(&seller, &payments, first.clone()), 404, "NOT_FOUND");
    error(
        owner.custom("POST", &payments, Some(first.clone()), false, Some(ORIGIN)),
        403,
        "CSRF_REJECTED",
    );
    error(
        create(&owner, &payments, json!({"method":"YAPE","amount_minor":0})),
        422,
        "VALIDATION_FAILED",
    );
    error(
        create(
            &owner,
            &payments,
            json!({"method":"TARJETA","amount_minor":1}),
        ),
        422,
        "VALIDATION_FAILED",
    );
    error(
        create(&owner, &fulfillment, prepare.clone()),
        409,
        "CONFLICT",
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

    let key = Uuid::new_v4();
    let receipt = post(&seller, &payments, first.clone(), key);
    assert_eq!(receipt.status, 201);
    assert_eq!(receipt.body["recording"], "MANUAL");
    assert_eq!(receipt.body["reference"], "SINTETICA-01");
    assert_eq!(receipt.body["balance_after_minor"], 3500);
    error(
        create(&seller, &fulfillment, prepare.clone()),
        409,
        "CONFLICT",
    );
    let balance = owner.call("GET", &format!("{orders}/{order}"), None);
    assert_eq!(balance.body["order"]["balance_minor"], 3500);
    error(
        post(
            &seller,
            &payments,
            json!({"method":"YAPE","amount_minor":1}),
            key,
        ),
        409,
        "CONFLICT",
    );

    let finish = json!({"method":"EFECTIVO","amount_minor":3500});
    let (a, b) = std::thread::scope(|scope| {
        let a = scope.spawn(|| create(&owner, &payments, finish.clone()));
        let b = scope.spawn(|| create(&seller, &payments, finish.clone()));
        (a.join().unwrap(), b.join().unwrap())
    });
    let mut statuses = [a.status, b.status];
    statuses.sort_unstable();
    assert_eq!(statuses, [201, 409]);
    assert_eq!(post(&seller, &payments, first, key).body, receipt.body);
    let first_page = owner.call("GET", &format!("{payments}?limit=1"), None);
    assert_eq!(first_page.status, 200);
    let cursor = first_page.body["next_cursor"].as_str().unwrap();
    let second_page = owner.call("GET", &format!("{payments}?limit=1&cursor={cursor}"), None);
    assert_eq!(second_page.status, 200);
    assert!(second_page.body["next_cursor"].is_null());
    assert_ne!(
        first_page.body["items"][0]["id"],
        second_page.body["items"][0]["id"]
    );

    error(
        create(&owner, &fulfillment, json!({"status":"DELIVERED"})),
        409,
        "CONFLICT",
    );
    let prepare_key = Uuid::new_v4();
    let prepared = post(&seller, &fulfillment, prepare.clone(), prepare_key);
    assert_eq!(prepared.status, 200);
    assert_eq!(prepared.body["from_status"], "PENDING");
    assert_eq!(
        create(&owner, &fulfillment, json!({"status":"SHIPPED"})).status,
        200
    );
    assert_eq!(
        create(&seller, &fulfillment, json!({"status":"DELIVERED"})).status,
        200
    );
    assert_eq!(
        post(&seller, &fulfillment, prepare, prepare_key).body,
        prepared.body
    );
    let history = owner.call("GET", &fulfillment, None);
    assert_eq!(history.status, 200);
    assert_eq!(history.body["items"].as_array().unwrap().len(), 3);
    assert_eq!(history.body["items"][2]["to_status"], "DELIVERED");
    let live_order = owner.call("GET", &format!("{orders}/{order}"), None);
    assert_eq!(live_order.body["order"]["balance_minor"], 0);
    assert_eq!(live_order.body["order"]["fulfillment_status"], "DELIVERED");
    assert_eq!(post(&owner, &orders, request, sale_key).body, sale.body);
    let dashboard = format!("{root}/dashboard");
    let report = seller.call("GET", &dashboard, None);
    assert_eq!(report.status, 200);
    assert_eq!(report.body["confirmed_orders"], 1);
    assert_eq!(report.body["sales_minor"], 4990);
    assert_eq!(report.body["payment_entries"], 2);
    assert_eq!(report.body["collected_minor"], 4990);
    assert_eq!(report.body["pending_orders"], 0);
    error(
        owner.call("GET", &format!("{dashboard}?day=2026-02-29"), None),
        400,
        "INVALID_REQUEST",
    );
    let day = report.body["day"].as_str().unwrap();
    let export = format!("{orders}/export?day={day}");
    let result = csv(&seller, &export);
    assert_eq!(result.status, 200);
    assert_eq!(
        header(&result.headers, "Content-Type"),
        Some("text/csv; charset=utf-8")
    );
    assert_eq!(header(&result.headers, "Cache-Control"), Some("no-store"));
    assert_eq!(header(&result.headers, "X-Report-Day"), Some(day));
    assert_eq!(
        header(&result.headers, "Content-Disposition"),
        Some(format!("attachment; filename=\"pedidos-{day}.csv\"").as_str()),
    );
    assert!(result.body.contains(r#""'@comprador""#));
    assert!(result.body.contains(r#""DELIVERED",PEN,4990,4990,0"#));
    assert!(!result.body.contains("solo-fixture"));
    error(
        Browser::default().call("GET", &export, None),
        401,
        "UNAUTHENTICATED",
    );
    support::fixture_deactivate(tenant, seller_id);
    error(seller.call("GET", &fulfillment, None), 404, "NOT_FOUND");
    error(seller.call("GET", &dashboard, None), 404, "NOT_FOUND");
    error(seller.call("GET", &export, None), 404, "NOT_FOUND");
    seller.call("POST", "/v1/auth/logout", None);
    owner.call("POST", "/v1/auth/logout", None);
}

#[test]
fn reservations_and_shop_deadlines_work_over_https() {
    let mut owner = Browser::default();
    let mut seller = Browser::default();
    support::signup(&mut owner);
    let (_, _, seller_id) = support::signup(&mut seller);
    let root = shop(&owner);
    let tenant: Uuid = root.rsplit('/').next().unwrap().parse().unwrap();
    let orders = format!("{root}/orders");
    let settings = format!("{root}/reservation-settings");
    let variant = stocked_variant(&owner, &root, "RES-HTTPS", 5, 4000);
    let buyer = customer(&owner, &root);
    let mut intent = payload(buyer, variant, 2);
    intent["kind"] = json!("RESERVATION");

    assert_eq!(
        owner.call("GET", &settings, None).body["reservation_ttl_minutes"],
        1440
    );
    error(seller.call("GET", &settings, None), 404, "NOT_FOUND");
    error(
        seller.call("GET", &format!("{orders}?kind=RESERVATION"), None),
        404,
        "NOT_FOUND",
    );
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

    let key = Uuid::new_v4();
    let created = post(&seller, &orders, intent.clone(), key);
    assert_eq!(created.status, 201, "{:?}", created.body);
    assert_eq!(created.body["order"]["commercial_status"], "HELD");
    assert_eq!(created.body["order"]["kind"], "RESERVATION");
    let order: Uuid = serde_json::from_value(created.body["order"]["id"].clone()).unwrap();
    let detail = format!("{orders}/{order}");
    let payments = format!("{detail}/payments");
    let before = created.body["order"]["expires_at"].clone();
    let ttl = json!({"reservation_ttl_minutes":60});
    error(
        seller.custom("PATCH", &settings, Some(ttl.clone()), false, Some(ORIGIN)),
        403,
        "CSRF_REJECTED",
    );
    error(
        write(&seller, "PATCH", &settings, ttl.clone(), Uuid::new_v4()),
        403,
        "FORBIDDEN",
    );
    let ttl_key = Uuid::new_v4();
    let updated = write(&owner, "PATCH", &settings, ttl.clone(), ttl_key);
    assert_eq!(updated.status, 200, "{:?}", updated.body);
    assert_eq!(updated.body["reservation_ttl_minutes"], 60);
    assert_eq!(
        write(
            &owner,
            "PATCH",
            &settings,
            json!({"reservation_ttl_minutes":30}),
            Uuid::new_v4()
        )
        .status,
        200
    );
    assert_eq!(
        write(&owner, "PATCH", &settings, ttl, ttl_key).body,
        updated.body
    );
    error(
        write(
            &owner,
            "PATCH",
            &settings,
            json!({"reservation_ttl_minutes":30}),
            ttl_key,
        ),
        409,
        "CONFLICT",
    );
    assert_eq!(
        seller.call("GET", &settings, None).body["reservation_ttl_minutes"],
        30
    );
    assert_eq!(
        owner
            .call("GET", &format!("{detail}?kind=RESERVATION"), None)
            .body["order"]["expires_at"],
        before
    );
    error(owner.call("GET", &detail, None), 404, "NOT_FOUND");
    error(
        owner.call("GET", &format!("{orders}?status=HELD"), None),
        400,
        "INVALID_REQUEST",
    );
    let holds = owner.call(
        "GET",
        &format!("{orders}?kind=RESERVATION&status=HELD&limit=1"),
        None,
    );
    assert_eq!(holds.body["items"][0]["id"], order.to_string());
    assert_eq!(holds.body["quota"]["used"], 1);
    error(
        create(&owner, &orders, payload(buyer, variant, 4)),
        409,
        "CONFLICT",
    );

    let deposit = json!({"method":"YAPE","amount_minor":2000});
    let payment_key = Uuid::new_v4();
    let paid = post(&seller, &payments, deposit.clone(), payment_key);
    assert_eq!(paid.status, 201);
    assert_eq!(paid.body["recording"], "MANUAL");
    assert_eq!(paid.body["balance_after_minor"], 6000);
    assert_eq!(
        seller.call("GET", &payments, None).body["items"][0],
        paid.body
    );
    error(
        create(&owner, &format!("{detail}/confirm"), json!({})),
        409,
        "CONFLICT",
    );
    assert_eq!(
        create(
            &seller,
            &payments,
            json!({"method":"PLIN","amount_minor":6000})
        )
        .status,
        201
    );
    let confirm_key = Uuid::new_v4();
    let confirmed = post(
        &seller,
        &format!("{detail}/confirm"),
        json!({}),
        confirm_key,
    );
    assert_eq!(confirmed.status, 200);
    assert_eq!(confirmed.body["order"]["id"], order.to_string());
    assert_eq!(confirmed.body["order"]["commercial_status"], "CONFIRMED");
    assert!(confirmed.body["order"]["confirmed_at"].is_string());
    assert_eq!(
        post(
            &seller,
            &format!("{detail}/confirm"),
            json!({}),
            confirm_key
        )
        .body,
        confirmed.body
    );
    assert_eq!(
        post(&seller, &payments, deposit, payment_key).body,
        paid.body
    );
    assert_eq!(
        post(&seller, &orders, intent.clone(), key).body,
        created.body
    );
    let default_list = owner.call("GET", &orders, None);
    assert_eq!(default_list.body["quota"]["used"], 1);
    let usage = owner.call("GET", &format!("{root}/subscription?include=usage"), None);
    assert_eq!(usage.status, 200);
    assert_eq!(
        usage.body["variants"],
        json!({"used":1,"limit":20,"remaining":19})
    );
    assert_eq!(
        usage.body["orders"],
        json!({"used":1,"limit":30,"remaining":29})
    );
    assert_eq!(
        usage.body["order_month_start"],
        default_list.body["quota"]["month_start"]
    );
    assert_eq!(default_list.body["items"][0]["id"], order.to_string());
    assert!(default_list.body["items"][0].get("kind").is_none());
    let variants = owner.call("GET", &format!("{root}/variants"), None);
    assert_eq!(variants.body["items"][0]["on_hand"], 3);
    assert_eq!(variants.body["items"][0]["reserved"], 0);
    assert_eq!(
        create(
            &seller,
            &format!("{detail}/fulfillment"),
            json!({"status":"PREPARING"})
        )
        .status,
        200
    );
    let new = create(&seller, &orders, intent);
    assert_eq!(new.status, 201);
    assert!(new.body["order"]["expires_at"].as_str().unwrap() < before.as_str().unwrap());
}

#[test]
fn expired_reservations_and_external_refunds_are_scoped_over_https() {
    let mut owner = Browser::default();
    let mut seller = Browser::default();
    let mut outsider = Browser::default();
    support::signup(&mut owner);
    let (_, _, seller_id) = support::signup(&mut seller);
    support::signup(&mut outsider);
    let root = shop(&owner);
    let other = shop(&outsider);
    let tenant: Uuid = root.rsplit('/').next().unwrap().parse().unwrap();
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
    let orders = format!("{root}/orders");
    let variant = sku(&owner, &root, "RES-EXP", 2);
    let mut intent = payload(customer(&owner, &root), variant, 1);
    intent["kind"] = json!("RESERVATION");
    let make_hold = |intent| {
        let reply = create(&owner, &orders, intent);
        assert_eq!(reply.status, 201);
        serde_json::from_value::<Uuid>(reply.body["order"]["id"].clone()).unwrap()
    };
    let unpaid = make_hold(intent.clone());
    let paid = make_hold(intent);
    let holds = format!("{orders}?kind=RESERVATION&status=HELD&limit=1");
    let first = owner.call("GET", &holds, None);
    let next = first.body["next_cursor"].as_str().unwrap();
    let second = owner.call("GET", &format!("{holds}&cursor={next}"), None);
    assert_ne!(first.body["items"][0]["id"], second.body["items"][0]["id"]);
    assert!(second.body["next_cursor"].is_null());
    let detail = format!("{orders}/{paid}");
    let payments = format!("{detail}/payments");
    let refunds = format!("{detail}/refunds");
    let money = json!({"method":"YAPE","amount_minor":2000});
    assert_eq!(create(&seller, &payments, money.clone()).status, 201);
    support::fixture_expire(tenant, unpaid, paid);

    let expired = owner.call(
        "GET",
        &format!("{orders}?kind=RESERVATION&status=EXPIRED"),
        None,
    );
    assert_eq!(expired.status, 200);
    assert_eq!(expired.body["items"][0]["id"], unpaid.to_string());
    let late = create(
        &owner,
        &format!("{orders}/{unpaid}/payments"),
        money.clone(),
    );
    assert!(
        late.status == 409 && late.body["message"].as_str().unwrap().contains("venció"),
        "El abono tardío requiere el conflicto de vencimiento: HTTP {}, código {}",
        late.status,
        late.body["code"]
    );
    error(late, 409, "CONFLICT");
    let review = owner.call(
        "GET",
        &format!("{orders}?kind=RESERVATION&status=REVIEW_REQUIRED"),
        None,
    );
    assert_eq!(review.body["items"][0]["id"], paid.to_string());
    error(outsider.call("GET", &refunds, None), 404, "NOT_FOUND");
    error(
        outsider.call("GET", &format!("{other}/orders/{paid}/refunds"), None),
        404,
        "NOT_FOUND",
    );
    error(create(&seller, &refunds, money.clone()), 403, "FORBIDDEN");
    error(create(&owner, &payments, money.clone()), 409, "CONFLICT");
    let explicit = json!({"method":"PLIN","amount_minor":100,"review_resolution":true});
    error(
        create(&seller, &payments, explicit.clone()),
        403,
        "FORBIDDEN",
    );
    assert_eq!(create(&owner, &payments, explicit).status, 201);
    let refund_key = Uuid::new_v4();
    let refund = post(&owner, &refunds, money.clone(), refund_key);
    assert_eq!(refund.status, 201);
    assert_eq!(refund.body["kind"], "REFUND");
    assert_eq!(refund.body["paid_after_minor"], 100);
    let final_refund = create(
        &owner,
        &refunds,
        json!({"method":"PLIN","amount_minor":100}),
    );
    assert_eq!(final_refund.body["paid_after_minor"], 0);
    let list = seller.call("GET", &format!("{refunds}?limit=1"), None);
    let cursor = list.body["next_cursor"].as_str().unwrap();
    assert_ne!(
        list.body["items"][0]["id"],
        seller
            .call("GET", &format!("{refunds}?limit=1&cursor={cursor}"), None)
            .body["items"][0]["id"]
    );
    let cancel = create(
        &owner,
        &format!("{detail}/cancel"),
        json!({"reason":"Devolución externa completa"}),
    );
    assert_eq!(cancel.body["order"]["commercial_status"], "CANCELLED");
    assert_eq!(post(&owner, &refunds, money, refund_key).body, refund.body);
    assert_eq!(
        seller.call("GET", &payments, None).body["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}
