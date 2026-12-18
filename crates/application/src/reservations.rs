//! Puerto de retención y consulta de reservas.
use crate::{
    sales::{OrderDetail, OrderPage, OrderQuota, OrderSummary, SaleActor},
    settlement::{PaymentReceipt, RecordPayment},
    StoreResult,
};
use liveventas_domain::{
    inventory::AdjustmentReason,
    reservations::{PaymentIntent, ReservationStatus, ReservationTtl},
    Uuid,
};
use std::future::Future;

pub use crate::sales::ConfirmSale as CreateReservation;

#[derive(Debug, PartialEq, Eq)]
pub struct ReservationDetail {
    pub detail: OrderDetail,
    pub expires_at: String,
    pub confirmed_at: Option<String>,
}

#[derive(Clone, Copy)]
pub struct ReservationOrder {
    pub actor: SaleActor,
    pub order: Uuid,
}

pub struct ReservationSummary {
    pub order: OrderSummary,
    pub expires_at: String,
    pub confirmed_at: Option<String>,
}

pub struct ReservationListing {
    pub items: Vec<ReservationSummary>,
    pub quota: OrderQuota,
}

pub trait ReservationStore {
    fn hold(
        &mut self,
        command: CreateReservation,
    ) -> impl Future<Output = StoreResult<ReservationDetail>>;

    fn get_reservation(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        order: Uuid,
    ) -> impl Future<Output = StoreResult<ReservationDetail>>;

    fn list_reservations(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        request_id: Uuid,
        page: OrderPage,
        status: Option<ReservationStatus>,
    ) -> impl Future<Output = StoreResult<ReservationListing>>;

    fn record_reservation_payment(
        &mut self,
        command: RecordPayment,
        intent: PaymentIntent,
    ) -> impl Future<Output = StoreResult<PaymentReceipt>>;

    fn record_refund(
        &mut self,
        command: RecordPayment,
    ) -> impl Future<Output = StoreResult<PaymentReceipt>>;

    fn list_refunds(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        order: Uuid,
        page: OrderPage,
    ) -> impl Future<Output = StoreResult<Vec<PaymentReceipt>>>;

    fn confirm_reservation(
        &mut self,
        command: ReservationOrder,
    ) -> impl Future<Output = StoreResult<ReservationDetail>>;

    fn cancel_reservation(
        &mut self,
        command: ReservationOrder,
        reason: AdjustmentReason,
    ) -> impl Future<Output = StoreResult<ReservationDetail>>;
}

pub trait ReservationSettingsStore {
    fn reservation_ttl(
        &mut self,
        user: Uuid,
        tenant: Uuid,
    ) -> impl Future<Output = StoreResult<ReservationTtl>>;

    fn set_reservation_ttl(
        &mut self,
        actor: SaleActor,
        ttl: ReservationTtl,
    ) -> impl Future<Output = StoreResult<ReservationTtl>>;
}
