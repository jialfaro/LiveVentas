//! Casos de uso y puerto transaccional; no depende del runtime ni de DTO HTTP.
pub mod catalog;
pub mod live;
pub mod operator;
pub mod reports;
pub mod reservations;
pub mod sales;
pub mod settlement;
use liveventas_domain::{
    billing::SubscriptionUsage, Member, Subscription, Tenant, TenantName, Uuid,
};
use std::future::Future;

#[derive(Debug, PartialEq, Eq)]
pub enum StoreError {
    NotFound,
    Forbidden,
    Conflict,
    ReservationPaymentExpired,
    Capacity,
    Invalid,
    Unavailable,
}
pub type StoreResult<T> = Result<T, StoreError>;

pub struct CreateTenant {
    pub user: Uuid,
    pub id: Uuid,
    pub name: TenantName,
    pub key: Uuid,
    pub request_id: Uuid,
}
pub struct AddSeller {
    pub user: Uuid,
    pub tenant: Uuid,
    pub target: Uuid,
    pub key: Uuid,
    pub request_id: Uuid,
}

pub trait TenancyStore {
    fn create(&mut self, command: CreateTenant) -> impl Future<Output = StoreResult<Tenant>>;
    fn list(
        &mut self,
        user: Uuid,
        after: Uuid,
        limit: i64,
    ) -> impl Future<Output = StoreResult<Vec<Tenant>>>;
    fn get(&mut self, user: Uuid, tenant: Uuid) -> impl Future<Output = StoreResult<Tenant>>;
    fn subscription(
        &mut self,
        user: Uuid,
        tenant: Uuid,
    ) -> impl Future<Output = StoreResult<Subscription>>;
    fn subscription_usage(
        &mut self,
        user: Uuid,
        tenant: Uuid,
    ) -> impl Future<Output = StoreResult<SubscriptionUsage>>;
    fn add_seller(&mut self, command: AddSeller) -> impl Future<Output = StoreResult<Member>>;
}

pub async fn onboard(
    store: &mut impl TenancyStore,
    user: Uuid,
    id: Uuid,
    name: &str,
    key: Uuid,
    request_id: Uuid,
) -> StoreResult<Tenant> {
    let name = TenantName::new(name).map_err(|_| StoreError::Invalid)?;
    store
        .create(CreateTenant {
            user,
            id,
            name,
            key,
            request_id,
        })
        .await
}
