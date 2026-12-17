//! Contratos públicos para ventas confirmadas.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConfirmSaleRequest {
    pub customer_id: Uuid,
    pub live_session_id: Option<Uuid>,
    pub items: Vec<SaleLineRequest>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SaleLineRequest {
    pub variant_id: Uuid,
    pub qty: i64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct OrderResponse {
    pub id: Uuid,
    pub customer_id: Uuid,
    pub live_session_id: Option<Uuid>,
    pub channel: String,
    pub commercial_status: String,
    pub fulfillment_status: String,
    pub currency: String,
    pub total_minor: i64,
    pub net_paid_minor: i64,
    pub balance_minor: i64,
    pub created_by: Uuid,
    pub created_at: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SaleLineResponse {
    pub variant_id: Uuid,
    pub qty: i64,
    pub unit_price_minor: i64,
    pub sku_snapshot: String,
    pub name_snapshot: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SaleResponse {
    pub order: OrderResponse,
    pub items: Vec<SaleLineResponse>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct OrderQuotaResponse {
    pub month_start: String,
    pub used: i32,
    pub max_orders: i32,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct OrderList {
    pub items: Vec<OrderResponse>,
    pub next_cursor: Option<String>,
    pub quota: OrderQuotaResponse,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RecordPaymentRequest {
    pub method: String,
    pub amount_minor: i64,
    pub reference: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PaymentReceiptResponse {
    pub id: Uuid,
    pub order_id: Uuid,
    pub recording: String,
    pub method: String,
    pub amount_minor: i64,
    pub reference: Option<String>,
    pub paid_after_minor: i64,
    pub balance_after_minor: i64,
    pub created_by: Uuid,
    pub created_at: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PaymentList {
    pub items: Vec<PaymentReceiptResponse>,
    pub next_cursor: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeFulfillmentRequest {
    pub status: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FulfillmentEventResponse {
    pub id: Uuid,
    pub order_id: Uuid,
    pub from_status: String,
    pub to_status: String,
    pub created_by: Uuid,
    pub created_at: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FulfillmentHistory {
    pub items: Vec<FulfillmentEventResponse>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SalesDashboardResponse {
    pub day: String,
    pub confirmed_orders: i64,
    pub sales_minor: i64,
    pub payment_entries: i64,
    pub collected_minor: i64,
    pub pending_orders: i64,
}
