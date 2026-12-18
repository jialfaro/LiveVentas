//! Contratos públicos del catálogo e inventario.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateProductRequest {
    pub name: String,
    pub variant: CreateVariantRequest,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateVariantRequest {
    pub sku: String,
    pub size: String,
    pub color: String,
    pub price_minor: i64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetVariantActiveRequest {
    pub active: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetVariantPriceRequest {
    pub price_minor: i64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VariantPriceChangeResponse {
    pub variant_id: Uuid,
    pub previous_price_minor: i64,
    pub price_minor: i64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdjustStockRequest {
    pub delta_on_hand: i64,
    pub reason: String,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct VariantResponse {
    pub id: Uuid,
    pub product_id: Uuid,
    pub product_name: String,
    pub sku: String,
    pub size: String,
    pub color: String,
    pub price_minor: i64,
    pub active: bool,
    pub on_hand: i64,
    pub reserved: i64,
    pub available: i64,
    pub created_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VariantList {
    pub items: Vec<VariantResponse>,
    pub next_cursor: Option<String>,
    pub active_variants: i64,
    pub max_variants: i32,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct MovementResponse {
    pub id: Uuid,
    pub variant_id: Uuid,
    pub delta_on_hand: i64,
    pub delta_reserved: i64,
    pub resulting_on_hand: i64,
    pub resulting_reserved: i64,
    pub reason: String,
    pub actor_id: Uuid,
    pub created_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MovementList {
    pub items: Vec<MovementResponse>,
    pub next_cursor: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateCustomerRequest {
    pub channel: String,
    pub handle: String,
    pub name: Option<String>,
    pub contact: Option<String>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CustomerResponse {
    pub id: Uuid,
    pub channel: String,
    pub handle: String,
    pub name: Option<String>,
    pub contact: Option<String>,
    pub created_at: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomerList {
    pub items: Vec<CustomerResponse>,
    pub next_cursor: Option<String>,
}
