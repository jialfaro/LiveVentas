use crate::SubscriptionUsageResponse;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperatorSessionResponse {
    pub mfa_verified: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VerifyOperatorMfa {
    pub code: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PaidPlanCode {
    Pro,
    Business,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActivateSubscriptionRequest {
    pub plan_code: PaidPlanCode,
    pub external_payment_verified: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperatorTenantResponse {
    pub name: String,
    pub usage: SubscriptionUsageResponse,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperatorTenantList {
    pub items: Vec<OperatorTenantResponse>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubscriptionPeriodResponse {
    pub plan_code: String,
    pub starts_at: String,
    pub ends_at: String,
    pub operator_id: Option<Uuid>,
    pub request_id: Option<Uuid>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubscriptionPeriodList {
    pub items: Vec<SubscriptionPeriodResponse>,
    pub next_cursor: Option<String>,
}
