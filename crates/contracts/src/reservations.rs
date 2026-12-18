//! Contratos públicos de reservas y de su plazo por tienda.
use crate::sales::{
    OrderQuotaResponse, OrderResponse, PaymentReceiptResponse, SaleLineRequest, SaleLineResponse,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OrderIntentKind {
    #[default]
    Sale,
    Reservation,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CreateOrderRequest {
    #[serde(default)]
    pub kind: OrderIntentKind,
    pub customer_id: Uuid,
    pub live_session_id: Option<Uuid>,
    pub items: Vec<SaleLineRequest>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReservationKind {
    Reservation,
}

#[derive(Deserialize, Serialize)]
pub struct ReservationOrderResponse {
    #[serde(flatten)]
    pub order: OrderResponse,
    pub kind: ReservationKind,
    pub expires_at: String,
    pub confirmed_at: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReservationResponse {
    pub order: ReservationOrderResponse,
    pub items: Vec<SaleLineResponse>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReservationList {
    pub items: Vec<ReservationOrderResponse>,
    pub next_cursor: Option<String>,
    pub quota: OrderQuotaResponse,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReservationPaymentRequest {
    pub method: String,
    pub amount_minor: i64,
    pub reference: Option<String>,
    #[serde(default)]
    pub review_resolution: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RefundKind {
    Refund,
}

#[derive(Deserialize, Serialize)]
pub struct RefundReceiptResponse {
    #[serde(flatten)]
    pub receipt: PaymentReceiptResponse,
    pub kind: RefundKind,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RefundList {
    pub items: Vec<RefundReceiptResponse>,
    pub next_cursor: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConfirmReservationRequest {}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CancelReservationRequest {
    pub reason: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SetReservationSettingsRequest {
    pub reservation_ttl_minutes: i32,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReservationSettingsResponse {
    pub tenant_id: Uuid,
    pub reservation_ttl_minutes: i32,
}
