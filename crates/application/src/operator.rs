use crate::StoreResult;
use liveventas_domain::{billing::SubscriptionUsage, Uuid};
use std::future::Future;

#[derive(Clone, Copy)]
pub enum PaidPlan {
    Pro,
    Business,
}

impl PaidPlan {
    pub fn code(self) -> &'static str {
        match self {
            Self::Pro => "PRO",
            Self::Business => "BUSINESS",
        }
    }
}

pub struct ActivatePeriod {
    pub user: Uuid,
    pub tenant: Uuid,
    pub plan: PaidPlan,
    pub key: Uuid,
    pub request_id: Uuid,
}

pub struct OperatorTenant {
    pub name: String,
    pub usage: SubscriptionUsage,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Period {
    pub plan_code: String,
    pub starts_at: String,
    pub ends_at: String,
    pub operator_id: Option<Uuid>,
    pub request_id: Option<Uuid>,
}

pub trait OperatorStore {
    fn list_tenants(
        &mut self,
        user: Uuid,
        after: Uuid,
        limit: i64,
    ) -> impl Future<Output = StoreResult<Vec<OperatorTenant>>>;

    fn history(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        before: Option<&str>,
        limit: i64,
    ) -> impl Future<Output = StoreResult<Vec<Period>>>;

    fn activate(&mut self, command: ActivatePeriod) -> impl Future<Output = StoreResult<Period>>;
}
