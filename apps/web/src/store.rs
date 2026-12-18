//! Sesión, navegación y operaciones compartidas de las vistas de tienda.
use crate::{
    catalog::{CatalogPanel, CustomerPanel},
    console::Client,
    sales::sales_panel,
};
use leptos::prelude::*;
use leptos_router::hooks::use_params_map;
use liveventas_contracts::TenantResponse;
use serde_json::Value;
use std::future::Future;
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum StorePage {
    Catalog,
    Customers,
    Sales,
}

#[component]
pub(crate) fn StoreWorkspace(page: StorePage) -> impl IntoView {
    let params = use_params_map();
    let client = Client::new();
    let scoped = RwSignal::new(None::<TenantResponse>);
    let notice = RwSignal::new(String::from("Cargando tienda…"));
    let signed_out = RwSignal::new(false);
    let revision = RwSignal::new(0_u64);
    Effect::new(move |_| {
        scoped.set(None);
        signed_out.set(false);
        notice.set("Cargando tienda…".into());
        let tenant = params
            .read()
            .get("tenant_id")
            .and_then(|id| Uuid::parse_str(&id).ok());
        let request = revision.get_untracked() + 1;
        revision.set(request);
        let Some(tenant) = tenant else {
            notice.set("Tienda no encontrada".into());
            return;
        };
        leptos::task::spawn_local(async move {
            let session = client.session().await;
            if revision.try_get_untracked() != Some(request) {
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
            if revision.try_get_untracked() != Some(request) {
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
                            <a href=format!("{base}/catalogo") aria-current=(page == StorePage::Catalog).then_some("page")>"Catálogo"</a>
                            <a href=format!("{base}/clientes") aria-current=(page == StorePage::Customers).then_some("page")>"Clientes"</a>
                            <a href=format!("{base}/ventas") aria-current=(page == StorePage::Sales).then_some("page")>"Ventas"</a>
                        </nav>
                        {match page {
                            StorePage::Catalog => view! { <CatalogPanel work owner=role=="OWNER" /> }.into_any(),
                            StorePage::Customers => view! { <CustomerPanel work /> }.into_any(),
                            StorePage::Sales => sales_panel(work, role == "OWNER").into_any(),
                        }}
                    }
                }
            />
        </main>
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Workspace {
    pub(crate) client: Client,
    pub(crate) tenant: Uuid,
    pub(crate) busy: RwSignal<bool>,
    pub(crate) message: RwSignal<String>,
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

    pub(crate) async fn get(self, path: &str) -> Result<Value, String> {
        self.client
            .call(
                "GET",
                &format!("/v1/tenants/{}{path}", self.tenant),
                None,
                None,
            )
            .await
    }

    pub(crate) async fn write(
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

    pub(crate) fn run(self, task: impl Future<Output = Result<(), String>> + 'static) {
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
pub(crate) fn Feedback(work: Workspace) -> impl IntoView {
    view! {
        <p class="commerce-feedback" role="status" id="commerce-feedback">
            {move || if work.busy.get() { "Cargando…".into() } else { work.message.get() }}
        </p>
    }
}

pub(crate) fn query_value(value: &str) -> String {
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
