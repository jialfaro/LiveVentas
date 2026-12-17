//! Catálogo, inventario y clientes.
use crate::store::{query_value, Feedback, StorePage, StoreWorkspace, Workspace};
use leptos::prelude::*;
use liveventas_contracts::catalog::*;
use serde_json::json;
use uuid::Uuid;

#[component]
pub fn Catalog() -> impl IntoView {
    view! { <StoreWorkspace page=StorePage::Catalog /> }
}

#[component]
pub fn Customers() -> impl IntoView {
    view! { <StoreWorkspace page=StorePage::Customers /> }
}

pub(crate) fn price_text(cents: i64) -> String {
    format!("S/ {}.{:02}", cents / 100, cents % 100)
}

/// Convierte PEN a céntimos sin redondeos ni punto flotante.
pub fn parse_price(value: &str) -> Option<i64> {
    let value = value.trim();
    let (whole, fraction) = value.split_once(['.', ',']).unwrap_or((value, ""));
    if whole.is_empty()
        || !whole.bytes().all(|ch| ch.is_ascii_digit())
        || fraction.len() > 2
        || !fraction.bytes().all(|ch| ch.is_ascii_digit())
    {
        return None;
    }
    let cents = match fraction.len() {
        0 => 0,
        1 => fraction.parse::<i64>().ok()? * 10,
        _ => fraction.parse::<i64>().ok()?,
    };
    whole
        .parse::<i64>()
        .ok()?
        .checked_mul(100)?
        .checked_add(cents)
}

fn change(signal: RwSignal<String>, key: RwSignal<Uuid>, event: leptos::ev::Event) {
    signal.set(event_target_value(&event));
    key.set(Uuid::new_v4());
}

mod customers;
mod inventory;
pub(crate) use customers::CustomerPanel;
pub(crate) use inventory::CatalogPanel;
