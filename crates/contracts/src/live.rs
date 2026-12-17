//! Contratos públicos de transmisiones por tienda.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StartLiveRequest {
    pub channel: String,
    pub label: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CloseLiveRequest {}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LiveResponse {
    pub id: Uuid,
    pub channel: String,
    pub label: String,
    pub started_by: Uuid,
    pub started_at: String,
    pub closed_by: Option<Uuid>,
    pub closed_at: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LiveList {
    pub items: Vec<LiveResponse>,
    pub next_cursor: Option<String>,
}
