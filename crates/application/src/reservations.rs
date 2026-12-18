//! Puerto de retención y consulta de reservas.
use crate::{
    sales::{OrderDetail, SaleActor},
    settlement::{PaymentReceipt, RecordPayment},
    StoreResult,
};
use liveventas_domain::{inventory::AdjustmentReason, reservations::PaymentIntent, Uuid};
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

    fn record_reservation_payment(
        &mut self,
        command: RecordPayment,
        intent: PaymentIntent,
    ) -> impl Future<Output = StoreResult<PaymentReceipt>>;

    fn record_refund(
        &mut self,
        command: RecordPayment,
    ) -> impl Future<Output = StoreResult<PaymentReceipt>>;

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
