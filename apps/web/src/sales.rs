//! Flujos de ventas para miembros de una tienda.
use crate::{
    catalog::{parse_price, price_text},
    store::{query_value, Feedback, StorePage, StoreWorkspace, Workspace},
};
use leptos::prelude::*;
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;
use uuid::Uuid;
use web_sys::js_sys::{Date, Intl::DateTimeFormatOptions};

mod checkout;
mod lives;
mod orders;
mod reports;

use checkout::Checkout;
use lives::Lives;
use orders::{Orders, OrdersState};
use reports::Reports;

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Checkout,
    Lives,
    Orders,
    Reports,
}
impl View {
    fn section(self) -> &'static str {
        match self {
            Self::Checkout => "venta-panel",
            Self::Lives => "transmisiones-panel",
            Self::Orders => "pedidos-panel",
            Self::Reports => "resumen-panel",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Checkout => "Nueva venta",
            Self::Lives => "Transmisiones",
            Self::Orders => "Pedidos",
            Self::Reports => "Resumen diario",
        }
    }
}

#[derive(Clone)]
struct LiveChoice {
    id: Uuid,
    label: String,
    closed: bool,
}

#[component]
pub fn Sales() -> impl IntoView {
    view! { <StoreWorkspace page=StorePage::Sales /> }
}

pub(crate) fn sales_panel(work: Workspace) -> impl IntoView {
    let page = RwSignal::new(View::Checkout);
    let active_live = RwSignal::new(None::<LiveChoice>);
    let orders = OrdersState::new(work);

    view! {
        <div class="sales-workspace" aria-busy=move || work.busy.get().to_string()>
            <h1>"Ventas"</h1>
            <nav class="sales-nav" aria-label="Ventas">
                {[View::Checkout, View::Lives, View::Orders, View::Reports].into_iter().map(|tab| view! {
                    <button class="secondary" type="button" aria-controls=tab.section()
                        aria-pressed=move || (page.get()==tab).to_string()
                        disabled=move || work.busy.get()
                        on:click=move |_| { work.message.set(String::new()); page.set(tab); }>
                        {tab.label()}
                    </button>
                }).collect_view()}
            </nav>
            <Feedback work />
            <section id=View::Checkout.section() aria-labelledby="checkout-title"
                hidden=move || page.get()!=View::Checkout>
                <Checkout work page active_live orders />
            </section>
            <section id=View::Lives.section() aria-labelledby="live-title"
                hidden=move || page.get()!=View::Lives>
                <Lives work page active_live />
            </section>
            <section id=View::Orders.section() aria-labelledby="orders-title"
                hidden=move || page.get()!=View::Orders>
                <Orders state=orders page />
            </section>
            <section id=View::Reports.section() aria-labelledby="dashboard-title"
                hidden=move || page.get()!=View::Reports>
                <Reports work page />
            </section>
        </div>
    }
}

async fn read<T: DeserializeOwned>(work: Workspace, path: &str) -> Result<T, String> {
    let response = work.get(path).await?;
    serde_json::from_value(response).map_err(|_| "Respuesta inesperada del servicio".into())
}

// Conserva la clave cuando se reintenta el mismo envío tras una respuesta incierta.
#[derive(Clone, Copy)]
struct Intent(RwSignal<Option<PendingWrite>>);

struct PendingWrite {
    path: String,
    payload: Value,
    key: Uuid,
}

impl Intent {
    fn new() -> Self {
        Self(RwSignal::new(None))
    }

    async fn send<T: DeserializeOwned>(
        self,
        work: Workspace,
        path: &str,
        payload: impl Serialize,
    ) -> Result<T, String> {
        let payload = serde_json::to_value(payload).map_err(|_| "Solicitud inválida")?;
        let prior = self
            .0
            .try_with_untracked(|intent| {
                intent
                    .as_ref()
                    .filter(|intent| intent.path == path && intent.payload == payload)
                    .map(|intent| intent.key)
            })
            .ok_or("La vista cambió")?;
        let key = prior.unwrap_or_else(Uuid::new_v4);
        if prior.is_none() {
            self.0.set(Some(PendingWrite {
                path: path.to_owned(),
                payload: payload.clone(),
                key,
            }));
        }
        let response = work.write("POST", path, payload, key).await?;
        let response =
            serde_json::from_value(response).map_err(|_| "Respuesta inesperada del servicio")?;
        self.0.try_set(None);
        Ok(response)
    }
}

fn with_cursor(path: &mut String, cursor: Option<&str>) {
    if let Some(cursor) = cursor {
        path.push(if path.contains('?') { '&' } else { '?' });
        path.push_str("cursor=");
        path.push_str(&query_value(cursor));
    }
}

fn channel_name(channel: &str) -> &str {
    match channel {
        "TIKTOK" => "TikTok",
        "INSTAGRAM" => "Instagram",
        "WHATSAPP" => "WhatsApp",
        "MANUAL" => "Manual",
        _ => channel,
    }
}

fn lima_time(utc: &str) -> String {
    let options = DateTimeFormatOptions::new();
    options.set_time_zone("America/Lima");
    Date::new(&utc.into())
        .to_locale_string("es-PE", &options)
        .as_string()
        .unwrap_or_default()
}
