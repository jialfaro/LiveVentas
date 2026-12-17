mod support;

use serde_json::{json, Value};
use support::{Browser, Reply, ORIGIN};
use uuid::Uuid;

fn write_as(browser: &Browser, verb: &str, path: &str, payload: Value, key: Uuid) -> Reply {
    support::request(
        &format!("{ORIGIN}{path}"),
        verb,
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
fn write(browser: &Browser, verb: &str, path: &str, payload: Value) -> Reply {
    write_as(browser, verb, path, payload, Uuid::new_v4())
}
fn product(sku: &str) -> Value {
    json!({"name":"Polo de algodón", "variant":{"sku":sku,"size":"M","color":"Azul","price_minor":4990}})
}
fn endpoint_tenant(browser: &Browser) -> String {
    let reply = write(
        browser,
        "POST",
        "/v1/tenants",
        json!({"name":"Tienda catálogo de prueba"}),
    );
    assert_eq!(reply.status, 201);
    reply.body["id"].as_str().unwrap().to_owned()
}
fn expect_error(reply: Reply, status: u16, code: &str) {
    assert_eq!(reply.status, status);
    assert_eq!(reply.body["code"], code);
}

#[test]
fn catalog_and_movements_are_scoped_paginated_and_idempotent() {
    let mut owner = Browser::default();
    let mut other = Browser::default();
    support::signup(&mut owner);
    let (_, _, other_id) = support::signup(&mut other);
    let id = endpoint_tenant(&owner);
    let root = format!("/v1/tenants/{id}");
    let products = format!("{root}/products");
    let variants = format!("{root}/variants");
    expect_error(
        Browser::default().call("GET", &variants, None),
        401,
        "UNAUTHENTICATED",
    );
    expect_error(other.call("GET", &variants, None), 404, "NOT_FOUND");
    expect_error(
        owner.custom(
            "POST",
            &products,
            Some(product("NO-CSRF")),
            false,
            Some(ORIGIN),
        ),
        403,
        "CSRF_REJECTED",
    );
    let wrong_method = owner.call("GET", &products, None);
    assert!(wrong_method
        .headers
        .to_ascii_lowercase()
        .lines()
        .any(|line| line.trim() == "allow: post"));
    expect_error(wrong_method, 405, "METHOD_NOT_ALLOWED");
    expect_error(
        owner.call("POST", &products, Some(product("NO-KEY"))),
        400,
        "INVALID_REQUEST",
    );
    let mut invalid = product("BAD-PRICE");
    invalid["variant"]["price_minor"] = json!(-1);
    expect_error(
        write(&owner, "POST", &products, invalid),
        422,
        "VALIDATION_FAILED",
    );
    let mut invalid = product("BAD-FIELD");
    invalid["variant"]["reserved"] = json!(1);
    expect_error(
        write(&owner, "POST", &products, invalid),
        400,
        "INVALID_REQUEST",
    );

    let key = Uuid::new_v4();
    let first = write_as(&owner, "POST", &products, product(" polo_01 "), key);
    assert_eq!(first.status, 201);
    assert_eq!(first.body["sku"], "POLO_01");
    assert_eq!(first.body["available"], 0);
    assert_eq!(first.body["price_minor"], 4990);
    let variant_id = first.body["id"].as_str().unwrap();
    let variant = format!("{variants}/{variant_id}");
    let adjustments = format!("{variant}/adjustments");
    let movements = format!("{variant}/movements");
    let product_id = first.body["product_id"].as_str().unwrap();
    let second = write(
        &owner,
        "POST",
        &format!("{products}/{product_id}/variants"),
        json!({"sku":"POLO02","size":"L","color":"Azul","price_minor":4990}),
    );
    assert_eq!(second.status, 201);
    assert_eq!(second.body["product_id"], product_id);
    let second_id = second.body["id"].as_str().unwrap();
    let second_adjustments = format!("{variants}/{second_id}/adjustments");
    let max = write(
        &owner,
        "POST",
        &second_adjustments,
        json!({"delta_on_hand":i64::MAX,"reason":"Límite sintético"}),
    );
    assert_eq!(max.status, 201);
    assert_eq!(max.body["resulting_on_hand"].as_i64(), Some(i64::MAX));
    expect_error(
        write(
            &owner,
            "POST",
            &second_adjustments,
            json!({"delta_on_hand":1,"reason":"Límite sintético"}),
        ),
        409,
        "CONFLICT",
    );
    let first_page = owner.call("GET", &format!("{variants}?q=algod%C3%B3n&limit=1"), None);
    assert_eq!(first_page.status, 200);
    assert_eq!(first_page.body["active_variants"], 2);
    assert_eq!(first_page.body["max_variants"], 20);
    let cursor = first_page.body["next_cursor"].as_str().unwrap();
    let second_page = owner.call(
        "GET",
        &format!("{variants}?q=algod%C3%B3n&limit=1&cursor={cursor}"),
        None,
    );
    assert_eq!(second_page.status, 200);
    assert_ne!(
        first_page.body["items"][0]["id"],
        second_page.body["items"][0]["id"]
    );
    assert!(second_page.body["next_cursor"].is_null());
    let literal = owner.call("GET", &format!("{variants}?q=_"), None);
    assert_eq!(literal.body["items"].as_array().unwrap().len(), 1);
    for qs in ["cursor=no", "limit=51", "q=a&q=b", "active=1"] {
        expect_error(
            owner.call("GET", &format!("{variants}?{qs}"), None),
            400,
            "INVALID_REQUEST",
        );
    }

    let adjustment_key = Uuid::new_v4();
    let add = json!({"delta_on_hand":5,"reason":" Conteo de prueba "});
    let movement = write_as(&owner, "POST", &adjustments, add.clone(), adjustment_key);
    assert_eq!(movement.status, 201);
    assert_eq!(movement.body["resulting_on_hand"], 5);
    assert_eq!(movement.body["reason"], "Conteo de prueba");
    expect_error(
        write(
            &owner,
            "POST",
            &adjustments,
            json!({"delta_on_hand":-6,"reason":"Conteo"}),
        ),
        409,
        "CONFLICT",
    );
    expect_error(
        write(
            &owner,
            "POST",
            &adjustments,
            json!({"delta_on_hand":0,"reason":"Conteo"}),
        ),
        422,
        "VALIDATION_FAILED",
    );
    let removal = write(
        &owner,
        "POST",
        &adjustments,
        json!({"delta_on_hand":-2,"reason":"Conteo"}),
    );
    assert_eq!(removal.status, 201);
    assert_eq!(removal.body["resulting_on_hand"], 3);
    let replay = write_as(&owner, "POST", &adjustments, add, adjustment_key);
    assert_eq!(replay.status, 201);
    assert_eq!(replay.body, movement.body);
    let replay = write_as(&owner, "POST", &products, product("POLO_01"), key);
    assert_eq!(replay.status, 201);
    assert_eq!(replay.body, first.body);
    expect_error(
        write_as(&owner, "POST", &products, product("DISTINTO"), key),
        409,
        "CONFLICT",
    );
    expect_error(
        write(&owner, "POST", &products, product("polo_01")),
        409,
        "CONFLICT",
    );
    let history = owner.call("GET", &format!("{movements}?limit=1"), None);
    assert_eq!(history.status, 200);
    let cursor = history.body["next_cursor"].as_str().unwrap();
    let tail = owner.call("GET", &format!("{movements}?limit=1&cursor={cursor}"), None);
    assert_eq!(tail.status, 200);
    assert_ne!(history.body["items"][0]["id"], tail.body["items"][0]["id"]);
    assert!(tail.body["next_cursor"].is_null());
    assert_eq!(
        write(&owner, "PATCH", &variant, json!({"active":false})).status,
        200
    );
    expect_error(
        write(
            &owner,
            "POST",
            &adjustments,
            json!({"delta_on_hand":1,"reason":"Conteo"}),
        ),
        409,
        "CONFLICT",
    );
    let inactive = owner.call("GET", &format!("{variants}?active=false"), None);
    assert_eq!(inactive.body["items"][0]["available"], 3);
    assert_eq!(inactive.body["active_variants"], 1);

    expect_error(other.call("GET", &movements, None), 404, "NOT_FOUND");
    expect_error(
        write(
            &other,
            "POST",
            &adjustments,
            json!({"delta_on_hand":1,"reason":"Conteo"}),
        ),
        404,
        "NOT_FOUND",
    );
    let other_tenant = endpoint_tenant(&other);
    assert_eq!(
        write(
            &other,
            "POST",
            &format!("/v1/tenants/{other_tenant}/products"),
            product("POLO_01")
        )
        .status,
        201
    );
    expect_error(
        other.call(
            "GET",
            &format!("/v1/tenants/{other_tenant}/variants/{variant_id}/movements"),
            None,
        ),
        404,
        "NOT_FOUND",
    );
    let tenant = Uuid::parse_str(&id).unwrap();
    support::fixture_plan(tenant);
    assert_eq!(
        write(
            &owner,
            "POST",
            &format!("{root}/memberships"),
            json!({"user_id":other_id})
        )
        .status,
        201
    );
    assert_eq!(other.call("GET", &movements, None).status, 200);
    expect_error(
        write(
            &other,
            "POST",
            &adjustments,
            json!({"delta_on_hand":1,"reason":"Conteo"}),
        ),
        403,
        "FORBIDDEN",
    );
    expect_error(
        write(&other, "PATCH", &variant, json!({"active":true})),
        403,
        "FORBIDDEN",
    );
    support::fixture_deactivate(tenant, other_id);
    expect_error(other.call("GET", &movements, None), 404, "NOT_FOUND");
    owner.call("POST", "/v1/auth/logout", None);
    other.call("POST", "/v1/auth/logout", None);
}

#[test]
fn free_quota_is_enforced_by_api_and_released_on_deactivation() {
    let mut browser = Browser::default();
    support::signup(&mut browser);
    let root = format!("/v1/tenants/{}", endpoint_tenant(&browser));
    let products = format!("{root}/products");
    let mut first = String::new();
    for index in 0..20 {
        let response = write(
            &browser,
            "POST",
            &products,
            product(&format!("PRENDA-{index}")),
        );
        assert_eq!(response.status, 201);
        if index == 0 {
            first = response.body["id"].as_str().unwrap().to_owned();
        }
    }
    let full = write(&browser, "POST", &products, product("EXTRA"));
    assert!(full.body["message"].as_str().unwrap().contains("variantes"));
    expect_error(full, 409, "CAPACITY_EXCEEDED");
    let variant = format!("{root}/variants/{first}");
    assert_eq!(
        write(&browser, "PATCH", &variant, json!({"active":false})).status,
        200
    );
    assert_eq!(
        write(&browser, "POST", &products, product("EXTRA")).status,
        201
    );
    expect_error(
        write(&browser, "PATCH", &variant, json!({"active":true})),
        409,
        "CAPACITY_EXCEEDED",
    );
    browser.call("POST", "/v1/auth/logout", None);
}
