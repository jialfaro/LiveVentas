//! Puerto de sesiones de transmisión con actor autenticado en el servidor.
use crate::StoreResult;
use liveventas_domain::{
    sales::{LiveChannel, LiveLabel},
    Uuid,
};
use std::future::Future;

#[derive(Clone, Copy)]
pub struct LiveActor {
    pub user: Uuid,
    pub tenant: Uuid,
    pub key: Uuid,
    pub request_id: Uuid,
}

#[derive(Clone)]
pub struct StartLive {
    pub actor: LiveActor,
    pub id: Uuid,
    pub channel: LiveChannel,
    pub label: LiveLabel,
}

#[derive(Clone, Copy)]
pub struct CloseLive {
    pub actor: LiveActor,
    pub id: Uuid,
}

pub struct LivePage {
    pub after: Uuid,
    pub limit: i64,
    pub open: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveSession {
    pub id: Uuid,
    pub channel: String,
    pub label: String,
    pub started_by: Uuid,
    pub started_at: String,
    pub closed_by: Option<Uuid>,
    pub closed_at: Option<String>,
}

pub trait LiveStore {
    fn start(&mut self, command: StartLive) -> impl Future<Output = StoreResult<LiveSession>>;
    fn close(&mut self, command: CloseLive) -> impl Future<Output = StoreResult<LiveSession>>;
    fn list(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        page: LivePage,
    ) -> impl Future<Output = StoreResult<Vec<LiveSession>>>;
}
