//! Uso del plan y capacidad disponible para operaciones nuevas.
use crate::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuotaUsage {
    used: i64,
    limit: i64,
}

impl QuotaUsage {
    pub fn new(used: i64, limit: i64) -> Option<Self> {
        (used >= 0 && limit >= 0).then_some(Self { used, limit })
    }

    pub fn used(self) -> i64 {
        self.used
    }

    pub fn limit(self) -> i64 {
        self.limit
    }

    pub fn remaining(self) -> i64 {
        (self.limit - self.used).max(0)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct SubscriptionUsage {
    pub tenant_id: Uuid,
    pub plan_code: String,
    pub price_minor: i64,
    pub order_month_start: String,
    pub variants: QuotaUsage,
    pub orders: QuotaUsage,
    pub members: QuotaUsage,
}
