//! Puerto de retención y consulta de reservas.
use crate::{sales::OrderDetail, StoreResult};
use liveventas_domain::Uuid;
use std::future::Future;

pub use crate::sales::ConfirmSale as CreateReservation;

#[derive(Debug, PartialEq, Eq)]
pub struct ReservationDetail {
    pub detail: OrderDetail,
    pub expires_at: String,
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
}
