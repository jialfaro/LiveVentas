//! Pantallas privadas por tienda. Fetch usa el mismo BFF que la consola.
use crate::console::Client;
use leptos::prelude::*;
use leptos_router::hooks::use_params_map;
use liveventas_contracts::{catalog::*, TenantResponse};
use serde_json::{json, Value};
use std::future::Future;
use uuid::Uuid;

#[component]
pub fn Catalog() -> impl IntoView {
    view! { <StoreWorkspace customers=false /> }
}

#[component]
pub fn Customers() -> impl IntoView {
    view! { <StoreWorkspace customers=true /> }
}

#[component]
fn StoreWorkspace(customers: bool) -> impl IntoView {
    let params = use_params_map();
    let client = Client::new();
    let scoped = RwSignal::new(None::<TenantResponse>);
    let notice = RwSignal::new(String::from("Cargando tienda…"));
    let signed_out = RwSignal::new(false);
    let requested = RwSignal::new(None::<Uuid>);
    Effect::new(move |_| {
        scoped.set(None);
        signed_out.set(false);
        notice.set("Cargando tienda…".into());
        let tenant = params
            .read()
            .get("tenant_id")
            .and_then(|id| Uuid::parse_str(&id).ok());
        requested.set(tenant);
        let Some(tenant) = tenant else {
            notice.set("Tienda no encontrada".into());
            return;
        };
        leptos::task::spawn_local(async move {
            let session = client.session().await;
            if requested.try_get_untracked() != Some(Some(tenant)) {
                return;
            }
            match session {
                Ok(session) if session["authenticated"].as_bool() == Some(true) => {}
                Ok(_) => {
                    signed_out.set(true);
                    notice.set("Inicia sesión para acceder a la tienda.".into());
                    return;
                }
                Err(error) => {
                    signed_out.set(true);
                    notice.set(error);
                    return;
                }
            }
            let response = client
                .call("GET", &format!("/v1/tenants/{tenant}"), None, None)
                .await;
            if requested.try_get_untracked() != Some(Some(tenant)) {
                return;
            }
            match response.and_then(|value| {
                serde_json::from_value::<TenantResponse>(value)
                    .map_err(|_| "Respuesta de tienda inesperada".into())
            }) {
                Ok(store) if store.id == tenant => {
                    notice.set(String::new());
                    scoped.set(Some(store));
                }
                Ok(_) => notice.set("Tienda no encontrada".into()),
                Err(error) => notice.set(error),
            }
        });
    });
    view! {
        <main class="console commerce">
            <header><a href="/tiendas" class="brand">"LiveVentas"</a><a href="/tiendas">"Mis tiendas"</a></header>
            <p role="status">{move || notice.get()}</p>
            <Show when=move || signed_out.get()><a href="/login">"Iniciar sesión"</a></Show>
            <For
                each=move || scoped.with(|store| store.iter().map(|s| (s.id, s.name.clone(), s.role.clone())).collect::<Vec<_>>())
                key=|(id, _, _)| *id
                children=move |(id, name, role)| {
                    let base = format!("/tiendas/{id}");
                    let work = Workspace::new(client, id);
                    view! {
                        <nav class="store-nav" aria-label="Operaciones de tienda">
                            <a href=base.clone()>{name}</a>
                            <a href=format!("{base}/catalogo") aria-current=if customers { None } else { Some("page") }>"Catálogo"</a>
                            <a href=format!("{base}/clientes") aria-current=if customers { Some("page") } else { None }>"Clientes"</a>
                        </nav>
                        {if customers { view! { <CustomerPanel work /> }.into_any() }
                         else { view! { <CatalogPanel work owner=role=="OWNER" /> }.into_any() }}
                    }
                }
            />
        </main>
    }
}

#[derive(Clone, Copy)]
struct Workspace {
    client: Client,
    tenant: Uuid,
    busy: RwSignal<bool>,
    message: RwSignal<String>,
}

impl Workspace {
    fn new(client: Client, tenant: Uuid) -> Self {
        Self {
            client,
            tenant,
            busy: RwSignal::new(false),
            message: RwSignal::new(String::new()),
        }
    }

    async fn get(self, path: &str) -> Result<Value, String> {
        self.client
            .call(
                "GET",
                &format!("/v1/tenants/{}{path}", self.tenant),
                None,
                None,
            )
            .await
    }

    async fn write(
        self,
        verb: &str,
        path: &str,
        payload: Value,
        key: Uuid,
    ) -> Result<Value, String> {
        self.client
            .call(
                verb,
                &format!("/v1/tenants/{}{path}", self.tenant),
                Some(payload),
                Some(key.to_string()),
            )
            .await
    }

    fn run(self, task: impl Future<Output = Result<(), String>> + 'static) {
        if self.busy.try_get_untracked() != Some(false) {
            return;
        }
        self.busy.set(true);
        self.message.set(String::new());
        leptos::task::spawn_local(async move {
            if self.busy.try_get_untracked().is_none() {
                return;
            }
            if let Err(error) = task.await {
                self.message.try_set(error);
            }
            self.busy.try_set(false);
        });
    }
}

#[component]
fn Feedback(work: Workspace) -> impl IntoView {
    view! {
        <p class="commerce-feedback" role="status" id="commerce-feedback">
            {move || if work.busy.get() { "Cargando…".into() } else { work.message.get() }}
        </p>
    }
}

fn query_value(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            use std::fmt::Write;
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

fn price_text(cents: i64) -> String {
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
use customers::CustomerPanel;
use inventory::CatalogPanel;
