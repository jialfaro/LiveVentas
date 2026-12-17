//! Puerto del checkout. Precios y actor provienen del servidor.
use crate::StoreResult;
use liveventas_domain::{sales::Cart, Uuid};
use std::future::Future;

#[derive(Clone, Copy)]
pub struct SaleActor {
    pub user: Uuid,
    pub tenant: Uuid,
    pub key: Uuid,
    pub request_id: Uuid,
}

pub struct ConfirmSale {
    pub actor: SaleActor,
    pub id: Uuid,
    pub customer: Uuid,
    pub live_session: Option<Uuid>,
    pub cart: Cart,
}

pub struct OrderPage {
    pub after: Uuid,
    pub limit: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct OrderSummary {
    pub id: Uuid,
    pub customer_id: Uuid,
    pub live_session_id: Option<Uuid>,
    pub channel: String,
    pub commercial_status: String,
    pub fulfillment_status: String,
    pub currency: String,
    pub total_minor: i64,
    pub net_paid_minor: i64,
    pub created_by: Uuid,
    pub created_at: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct OrderLine {
    pub variant_id: Uuid,
    pub qty: i64,
    pub unit_price_minor: i64,
    pub sku_snapshot: String,
    pub name_snapshot: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct OrderDetail {
    pub order: OrderSummary,
    pub items: Vec<OrderLine>,
}

pub struct OrderQuota {
    pub month_start: String,
    pub used: i32,
    pub max_orders: i32,
}

pub struct OrderListing {
    pub items: Vec<OrderSummary>,
    pub quota: OrderQuota,
}

pub trait SalesStore {
    fn confirm(&mut self, command: ConfirmSale) -> impl Future<Output = StoreResult<OrderDetail>>;
    fn get(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        order: Uuid,
    ) -> impl Future<Output = StoreResult<OrderDetail>>;
    fn list(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        page: OrderPage,
    ) -> impl Future<Output = StoreResult<OrderListing>>;
}
