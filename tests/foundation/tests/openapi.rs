//! Verifica sintaxis OpenAPI 3.0, referencias locales y DTO públicos del recorte.
#[test]
fn openapi_parses_and_resolves_local_references() {
    let source = include_str!("../../../contracts/openapi.json");
    let api: openapiv3::OpenAPI = serde_json::from_str(source).unwrap();
    assert_eq!(api.openapi, "3.0.3");
    assert_eq!(api.paths.paths.len(), 26);
    let json: serde_json::Value = serde_json::from_str(source).unwrap();
    check_references(&json, &json);
    let mut operations = std::collections::BTreeSet::new();
    for (_, item) in &api.paths.paths {
        for (_, operation) in item.as_item().unwrap().iter() {
            assert!(operations.insert(operation.operation_id.as_ref().unwrap()));
        }
    }
    assert_eq!(operations.len(), 32);
    for name in [
        "Credentials",
        "ConfirmEmail",
        "CreateTenantRequest",
        "AddSellerRequest",
        "CreateProductRequest",
        "CreateVariantRequest",
        "SetVariantActiveRequest",
        "AdjustStockRequest",
        "CreateCustomerRequest",
        "StartLiveRequest",
        "CloseLiveRequest",
        "ConfirmSaleRequest",
        "SaleLineRequest",
        "RecordPaymentRequest",
        "ChangeFulfillmentRequest",
    ] {
        assert_eq!(
            json["components"]["schemas"][name]["additionalProperties"],
            false
        );
    }
    assert!(json["paths"]["/health"]["get"]["responses"]["200"].is_object());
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
