//! DTO públicos de /v1. Sin entidades, credenciales ni roles privilegiados.
pub mod catalog;
pub mod live;
pub mod operator;
pub mod reservations;
pub mod sales;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct HealthResponse {
    pub status: String,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    NotFound,
    MethodNotAllowed,
    InvalidRequest,
    ValidationFailed,
    Unauthenticated,
    Forbidden,
    CsrfRejected,
    MfaRequired,
    Conflict,
    CapacityExceeded,
    RateLimited,
    Unavailable,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ApiError {
    pub code: ErrorCode,
    pub message: String,
    pub request_id: Uuid,
}

// No Debug para payloads que contienen credenciales; nunca registrar el body.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Credentials {
    pub email: String,
    pub password: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfirmEmail {
    pub email: String,
    pub code: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionResponse {
    pub authenticated: bool,
    pub user_id: Option<Uuid>,
    pub csrf_token: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MessageResponse {
    pub message: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateTenantRequest {
    pub name: String,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TenantResponse {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub created_at: String,
    pub role: String,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TenantList {
    pub items: Vec<TenantResponse>,
    pub next_cursor: Option<String>,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubscriptionResponse {
    pub tenant_id: Uuid,
    pub plan_code: String,
    pub price_minor: i64,
    pub max_members: i32,
    pub active_members: i32,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuotaUsageResponse {
    pub used: i64,
    pub limit: i64,
    pub remaining: i64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubscriptionUsageResponse {
    pub tenant_id: Uuid,
    pub plan_code: String,
    pub price_minor: i64,
    pub order_month_start: String,
    pub variants: QuotaUsageResponse,
    pub orders: QuotaUsageResponse,
    pub members: QuotaUsageResponse,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddSellerRequest {
    pub user_id: Uuid,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemberResponse {
    pub tenant_id: Uuid,
    pub user_id: Uuid,
    pub role: String,
}
