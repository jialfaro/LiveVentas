//! Operaciones que registran el cobro y el despacho de una venta.
use crate::{
    sales::{OrderPage, SaleActor},
    StoreResult,
};
use liveventas_domain::{
    settlement::{Fulfillment, ManualPayment},
    Uuid,
};
use std::future::Future;

#[derive(Clone)]
pub struct RecordPayment {
    pub actor: SaleActor,
    pub order: Uuid,
    pub id: Uuid,
    pub payment: ManualPayment,
}

#[derive(Clone, Copy)]
pub struct ChangeFulfillment {
    pub actor: SaleActor,
    pub order: Uuid,
    pub id: Uuid,
    pub to: Fulfillment,
}

#[derive(Debug, PartialEq, Eq)]
pub struct PaymentReceipt {
    pub id: Uuid,
    pub order_id: Uuid,
    pub method: String,
    pub amount_minor: i64,
    pub reference: Option<String>,
    pub paid_after_minor: i64,
    pub balance_after_minor: i64,
    pub created_by: Uuid,
    pub created_at: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct FulfillmentEvent {
    pub id: Uuid,
    pub order_id: Uuid,
    pub from_status: String,
    pub to_status: String,
    pub created_by: Uuid,
    pub created_at: String,
}

pub trait SettlementStore {
    fn record_payment(
        &mut self,
        command: RecordPayment,
    ) -> impl Future<Output = StoreResult<PaymentReceipt>>;
    fn change_fulfillment(
        &mut self,
        command: ChangeFulfillment,
    ) -> impl Future<Output = StoreResult<FulfillmentEvent>>;
    fn list_payments(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        order: Uuid,
        page: OrderPage,
    ) -> impl Future<Output = StoreResult<Vec<PaymentReceipt>>>;
    fn fulfillment_history(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        order: Uuid,
    ) -> impl Future<Output = StoreResult<Vec<FulfillmentEvent>>>;
}
