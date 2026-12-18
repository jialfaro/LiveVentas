//! Verifica sintaxis OpenAPI 3.0, referencias locales y DTO públicos del recorte.
#[test]
fn openapi_parses_and_resolves_local_references() {
    let source = include_str!("../../../contracts/openapi.json");
    let api: openapiv3::OpenAPI = serde_json::from_str(source).unwrap();
    assert_eq!(api.openapi, "3.0.3");
    assert_eq!(api.paths.paths.len(), 35);
    let json: serde_json::Value = serde_json::from_str(source).unwrap();
    check_references(&json, &json);
    let mut operations = std::collections::BTreeSet::new();
    for (_, item) in &api.paths.paths {
        for (_, operation) in item.as_item().unwrap().iter() {
            assert!(operations.insert(operation.operation_id.as_ref().unwrap()));
        }
    }
    assert_eq!(operations.len(), 44);
    for name in [
        "Credentials",
        "ConfirmEmail",
        "CreateTenantRequest",
        "AddSellerRequest",
        "CreateProductRequest",
        "CreateVariantRequest",
        "SetVariantActiveRequest",
        "SetVariantPriceRequest",
        "VariantPriceChangeResponse",
        "AdjustStockRequest",
        "CreateCustomerRequest",
        "StartLiveRequest",
        "CloseLiveRequest",
        "ConfirmSaleRequest",
        "SaleLineRequest",
        "RecordPaymentRequest",
        "ChangeFulfillmentRequest",
        "ReservationPaymentRequest",
        "CancelReservationRequest",
        "ConfirmReservationRequest",
        "SetReservationSettingsRequest",
        "ActivateSubscriptionRequest",
        "VerifyOperatorMfa",
        "OperatorSessionResponse",
        "OperatorTenantResponse",
        "OperatorTenantList",
        "SubscriptionPeriodResponse",
        "SubscriptionPeriodList",
    ] {
        assert_eq!(
            json["components"]["schemas"][name]["additionalProperties"],
            false
        );
    }
    assert!(json["paths"]["/health"]["get"]["responses"]["200"].is_object());
    let subscription = &json["paths"]["/tenants/{tenantId}/subscription"]["get"];
    assert_eq!(
        subscription["parameters"][0]["schema"]["enum"],
        serde_json::json!(["usage"])
    );
    assert_eq!(
        subscription["responses"]["200"]["content"]["application/json"]["schema"]["oneOf"],
        serde_json::json!([
            {"$ref":"#/components/schemas/SubscriptionResponse"},
            {"$ref":"#/components/schemas/SubscriptionUsageResponse"}
        ])
    );
    assert_eq!(
        json["components"]["schemas"]["ApiError"]["additionalProperties"],
        false
    );
}

fn check_references(value: &serde_json::Value, root: &serde_json::Value) {
    match value {
        serde_json::Value::Object(map) => {
            if let Some(reference) = map.get("$ref") {
                let reference = reference.as_str().unwrap();
                assert!(reference.starts_with("#/"));
                assert!(
                    root.pointer(&reference[1..]).is_some(),
                    "Referencia sin resolver: {reference}"
                );
            }
            for value in map.values() {
                check_references(value, root);
            }
        }
        serde_json::Value::Array(values) => {
            for value in values {
                check_references(value, root);
            }
        }
        _ => {}
    }
}

#[test]
fn reservation_draft_validates_and_preserves_existing_sale_payloads() {
    let source = include_str!("../../../specs/004-reservations/contracts/openapi.json");
    let api: openapiv3::OpenAPI = serde_json::from_str(source).unwrap();
    let active: serde_json::Value =
        serde_json::from_str(include_str!("../../../contracts/openapi.json")).unwrap();
    let draft: serde_json::Value = serde_json::from_str(source).unwrap();
    let schemas = &draft["components"]["schemas"];
    check_references(&draft, &draft);
    assert_eq!(api.openapi, "3.0.3");
    assert_eq!(api.paths.paths.len(), 7);
    let mut operations = std::collections::BTreeSet::new();
    for (_, item) in &api.paths.paths {
        for (_, operation) in item.as_item().unwrap().iter() {
            assert!(operations.insert(operation.operation_id.as_deref().unwrap()));
        }
    }
    assert_eq!(operations.len(), 11);

    let sale_schemas = &active["components"]["schemas"];
    for (path, item) in draft["paths"].as_object().unwrap() {
        assert_eq!(item, &active["paths"][path], "Ruta de reservas {path}");
    }
    for (name, schema) in schemas.as_object().unwrap() {
        assert_eq!(schema, &sale_schemas[name], "Esquema de reservas {name}");
    }
    let mut sale_intent = schemas["SaleIntentRequest"].clone();
    assert_eq!(
        sale_intent["properties"]
            .as_object_mut()
            .unwrap()
            .remove("kind")
            .unwrap()["enum"],
        serde_json::json!(["SALE"])
    );
    assert_eq!(sale_intent, sale_schemas["ConfirmSaleRequest"]);
    for name in ["SaleResponse", "OrderList", "PaymentReceiptResponse"] {
        assert_eq!(schemas[name], sale_schemas[name]);
    }
    let reservation = &schemas["CreateReservationRequest"];
    assert_eq!(reservation["additionalProperties"], false);
    assert_eq!(
        reservation["required"],
        serde_json::json!(["customer_id", "items", "kind"])
    );
    assert_eq!(
        reservation["properties"]["kind"]["enum"],
        serde_json::json!(["RESERVATION"])
    );
    let mut payment = schemas["ReservationPaymentRequest"].clone();
    assert_eq!(
        payment["properties"]
            .as_object_mut()
            .unwrap()
            .remove("review_resolution")
            .unwrap()["default"],
        false
    );
    assert_eq!(payment, sale_schemas["RecordPaymentRequest"]);
    assert_eq!(
        schemas["ReservationSettingsResponse"]["properties"]["reservation_ttl_minutes"]["default"],
        1440
    );
}
