//! Consola de plataforma. La API vuelve a verificar permisos y MFA en cada acción.
use crate::{
    console::{Client, ClientError},
    lima_time,
};
use leptos::prelude::*;
use liveventas_contracts::{
    operator::{
        OperatorSessionResponse, OperatorTenantList, OperatorTenantResponse, PaidPlanCode,
        SubscriptionPeriodList, SubscriptionPeriodResponse,
    },
    ErrorCode,
};
use serde::de::DeserializeOwned;
use serde_json::json;
use std::future::Future;
use uuid::Uuid;

const STORES: &str = "/v1/operator/tenants";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    Loading,
    Login,
    Totp,
    Granted,
    Denied,
    Unavailable,
}

#[derive(Clone, Copy)]
struct Panel {
    client: Client,
    access: RwSignal<Access>,
    busy: RwSignal<bool>,
    feedback: RwSignal<String>,
    shops: RwSignal<Vec<OperatorTenantResponse>>,
    shop_cursor: RwSignal<Option<String>>,
    selected: RwSignal<Option<(Uuid, String)>>,
    periods: RwSignal<Vec<SubscriptionPeriodResponse>>,
    period_cursor: RwSignal<Option<String>>,
    plan: RwSignal<PaidPlanCode>,
    verified_payment: RwSignal<bool>,
    key: RwSignal<Uuid>,
}

impl Panel {
    fn new() -> Self {
        Self {
            client: Client::new(),
            access: RwSignal::new(Access::Loading),
            busy: RwSignal::new(true),
            feedback: RwSignal::new(String::new()),
            shops: RwSignal::new(Vec::new()),
            shop_cursor: RwSignal::new(None),
            selected: RwSignal::new(None),
            periods: RwSignal::new(Vec::new()),
            period_cursor: RwSignal::new(None),
            plan: RwSignal::new(PaidPlanCode::Pro),
            verified_payment: RwSignal::new(false),
            key: RwSignal::new(Uuid::new_v4()),
        }
    }

    fn clear(self) {
        self.shops.try_set(Vec::new());
        self.shop_cursor.try_set(None);
        self.selected.try_set(None);
        self.periods.try_set(Vec::new());
        self.period_cursor.try_set(None);
        self.verified_payment.try_set(false);
        self.key.try_set(Uuid::new_v4());
    }

    fn error(self, error: ClientError) {
        let access = match (error.status, error.code) {
            (_, Some(ErrorCode::MfaRequired)) => Some(Access::Totp),
            (Some(403), Some(ErrorCode::Forbidden)) => Some(Access::Denied),
            (Some(401), _) => Some(Access::Login),
            _ if self.access.get_untracked() == Access::Loading => Some(Access::Unavailable),
            _ => None,
        };
        if let Some(access) = access {
            self.clear();
            self.access.set(access);
        }
        self.feedback.set(error.message);
    }

    async fn read<T: DeserializeOwned>(self, path: &str) -> Result<T, ClientError> {
        let value = self.client.call_response("GET", path, None, None).await?;
        serde_json::from_value(value).map_err(|_| "Respuesta inesperada del servicio".into())
    }

    async fn enter(self) -> Result<(), ClientError> {
        let session: OperatorSessionResponse = self.read("/v1/operator/session").await?;
        if session.mfa_verified {
            self.load_shops(None).await?;
            self.access.try_set(Access::Granted);
        } else {
            self.clear();
            self.access.try_set(Access::Totp);
        }
        Ok(())
    }

    fn open(self) {
        self.access.set(Access::Loading);
        self.launch(async move {
            let session = self.client.session_response().await?;
            if session["authenticated"] == true {
                self.enter().await
            } else {
                self.access.try_set(Access::Login);
                Ok(())
            }
        });
    }

    fn launch(self, task: impl Future<Output = Result<(), ClientError>> + 'static) {
        self.busy.set(true);
        self.feedback.set(String::new());
        leptos::task::spawn_local(async move {
            let result = task.await;
            if self.busy.try_get_untracked().is_some() {
                if let Err(error) = result {
                    self.error(error);
                }
                self.busy.set(false);
            }
        });
    }

    async fn load_shops(self, cursor: Option<String>) -> Result<(), ClientError> {
        let path = page(STORES, cursor.as_deref());
        let shops: OperatorTenantList = self.read(&path).await?;
        self.shops.try_update(|items| {
            if cursor.is_none() {
                items.clear();
            }
            items.extend(shops.items);
        });
        self.shop_cursor.try_set(shops.next_cursor);
        Ok(())
    }

    async fn load_history(self, shop: Uuid, cursor: Option<String>) -> Result<(), ClientError> {
        let path = page(&history_path(shop), cursor.as_deref());
        let periods: SubscriptionPeriodList = self.read(&path).await?;
        self.periods.try_update(|items| {
            if cursor.is_none() {
                items.clear();
            }
            items.extend(periods.items);
        });
        self.period_cursor.try_set(periods.next_cursor);
        Ok(())
    }

    fn select(self, id: Uuid, name: String) {
        self.selected.set(Some((id, name)));
        self.periods.set(Vec::new());
        self.period_cursor.set(None);
        self.plan.set(PaidPlanCode::Pro);
        self.verified_payment.set(false);
        self.key.set(Uuid::new_v4());
        self.launch(self.load_history(id, None));
    }

    async fn activate(self, shop: Uuid) -> Result<(), ClientError> {
        let plan = self.plan.try_get_untracked().ok_or("La vista cambió")?;
        let key = self.key.try_get_untracked().ok_or("La vista cambió")?;
        let paid = self
            .verified_payment
            .try_get_untracked()
            .ok_or("La vista cambió")?;
        let input = json!({ "plan_code": plan, "external_payment_verified": paid });
        let result = self
            .client
            .call_response(
                "POST",
                &history_path(shop),
                Some(input),
                Some(key.to_string()),
            )
            .await?;
        let period: SubscriptionPeriodResponse =
            serde_json::from_value(result).map_err(|_| "Respuesta inesperada del servicio")?;
        self.verified_payment.try_set(false);
        self.key.try_set(Uuid::new_v4());
        let confirmation = format!(
            "Plan {} activado hasta el {} (Lima).",
            period.plan_code,
            lima_time(&period.ends_at)
        );
        let refreshed = async {
            self.load_history(shop, None).await?;
            self.load_shops(None).await
        }
        .await;
        if let Err(mut error) = refreshed {
            error.message = format!("{confirmation} {}", error.message);
            return Err(error);
        }
        self.feedback.try_set(confirmation);
        Ok(())
    }
}

fn page(base: &str, cursor: Option<&str>) -> String {
    match cursor {
        Some(cursor) => format!("{base}?cursor={cursor}"),
        None => base.to_owned(),
    }
}

fn history_path(shop: Uuid) -> String {
    format!("{STORES}/{shop}/subscriptions")
}

#[component]
pub fn Admin() -> impl IntoView {
    let panel = Panel::new();
    Effect::new(move |_| panel.open());
    let logout = move |_| {
        panel.launch(async move {
            let result = panel
                .client
                .call_response("POST", "/v1/auth/logout", None, None)
                .await;
            panel.clear();
            panel.access.try_set(Access::Login);
            result.map(|_| ())
        });
    };
    view! {
        <main class="admin" aria-busy=move || panel.busy.get().to_string()>
            <header class="admin-header">
                <a class="brand" href="/admin">"LiveVentas"</a>
                <nav aria-label="Administración de plataforma">
                    <Show when=move || panel.access.get() == Access::Granted>
                        <a href="#admin-shops">"Tiendas"</a>
                    </Show>
                    <Show when=move || matches!(panel.access.get(), Access::Totp | Access::Granted | Access::Denied)>
                        <button type="button" id="admin-logout" on:click=logout disabled=move || panel.busy.get()>"Cerrar sesión"</button>
                    </Show>
                </nav>
            </header>
            <h1>"Administración de plataforma"</h1>
            <p class="admin-feedback" role="status">{move || panel.feedback.get()}</p>
            {move || match panel.access.get() {
                Access::Loading => view! { <p>"Comprobando la sesión…"</p> }.into_any(),
                Access::Login => view! { <AdminLogin panel=panel /> }.into_any(),
                Access::Totp => view! { <AdminTotp panel=panel /> }.into_any(),
                Access::Granted => view! { <AdminWorkspace panel=panel /> }.into_any(),
                Access::Denied => view! { <p class="admin-card" id="admin-denied">"Se requiere una membresía de operador y un autenticador aprobado."</p> }.into_any(),
                Access::Unavailable => view! { <button type="button" on:click=move |_| panel.open() disabled=move || panel.busy.get()>"Reintentar"</button> }.into_any(),
            }}
        </main>
    }
}

#[component]
fn AdminLogin(panel: Panel) -> impl IntoView {
    let email = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    view! {
        <section class="admin-card admin-auth">
            <h2>"Acceso de operador"</h2>
            <form on:submit=move |event| {
                event.prevent_default();
                if panel.busy.get_untracked() { return; }
                let credentials = json!({"email": email.get_untracked(), "password": password.get_untracked()});
                password.set(String::new());
                panel.launch(async move {
                    panel.client.call_response("POST", "/v1/auth/login", Some(credentials), None).await?;
                    panel.enter().await
                });
            }>
                <label for="admin-email">"Correo electrónico"</label>
                <input id="admin-email" type="email" autocomplete="username" required
                    on:input=move |ev| email.set(event_target_value(&ev)) />
                <label for="admin-password">"Contraseña"</label>
                <input id="admin-password" type="password" autocomplete="current-password" required
                    prop:value=move || password.get() on:input=move |ev| password.set(event_target_value(&ev)) />
                <button id="admin-login" disabled=move || panel.busy.get()>"Iniciar sesión"</button>
            </form>
        </section>
    }
}

#[component]
fn AdminTotp(panel: Panel) -> impl IntoView {
    let code = RwSignal::new(String::new());
    view! {
        <section class="admin-card admin-auth">
            <h2>"Verifica tu identidad"</h2>
            <p>"Ingresa el código de seis dígitos de tu aplicación de autenticación."</p>
            <form on:submit=move |event| {
                event.prevent_default();
                if panel.busy.get_untracked() { return; }
                let input = json!({"code": code.get_untracked()});
                code.set(String::new());
                panel.launch(async move {
                    panel.client.call_response("POST", "/v1/operator/mfa", Some(input), None).await?;
                    panel.enter().await
                });
            }>
                <label for="admin-totp">"Código de autenticador"</label>
                <input id="admin-totp" type="text" inputmode="numeric" autocomplete="one-time-code" required
                    minlength="6" maxlength="6" pattern="[0-9]{6}"
                    prop:value=move || code.get() on:input=move |ev| code.set(event_target_value(&ev)) />
                <button id="admin-verify" disabled=move || panel.busy.get()>"Verificar código"</button>
            </form>
        </section>
    }
}

#[component]
fn AdminWorkspace(panel: Panel) -> impl IntoView {
    view! {
        <div class="admin-workspace">
            <section id="admin-shops" aria-labelledby="admin-shops-title">
                <h2 id="admin-shops-title">"Tiendas"</h2>
                <Show when=move || panel.shops.with(Vec::is_empty)><p>"Aún no hay tiendas."</p></Show>
                <ul class="admin-list">
                    {move || panel.shops.with(|shops| shops.iter().map(|shop| {
                        let id = shop.usage.tenant_id;
                        let name = shop.name.clone();
                        let plan = shop.usage.plan_code.clone();
                        let quota = |q: &liveventas_contracts::QuotaUsageResponse| format!("{} / {}", q.used, q.limit);
                        let variants = quota(&shop.usage.variants);
                        let orders = quota(&shop.usage.orders);
                        let members = quota(&shop.usage.members);
                        view! {
                            <li class="admin-card" data-shop=id.to_string()>
                                <div class="admin-row"><h3>{name.clone()}</h3><span class="admin-plan">{plan}</span></div>
                                <dl class="admin-quotas">
                                    <div><dt>"Variantes"</dt><dd>{variants}</dd></div>
                                    <div><dt>"Pedidos del mes"</dt><dd>{orders}</dd></div>
                                    <div><dt>"Miembros"</dt><dd>{members}</dd></div>
                                </dl>
                                <button type="button" class="admin-secondary" disabled=move || panel.busy.get()
                                    on:click=move |_| panel.select(id, name.clone())>"Ver suscripción"</button>
                            </li>
                        }
                    }).collect_view())}
                </ul>
                <Show when=move || panel.shop_cursor.with(Option::is_some)>
                    <button type="button" id="admin-more-shops" class="admin-secondary" disabled=move || panel.busy.get()
                        on:click=move |_| panel.launch(panel.load_shops(panel.shop_cursor.get_untracked()))>"Más tiendas"</button>
                </Show>
            </section>
            {move || panel.selected.get().map(|(shop, name)| view! { <AdminSubscription panel=panel shop=shop name=name /> })}
        </div>
    }
}

#[component]
fn AdminSubscription(panel: Panel, shop: Uuid, name: String) -> impl IntoView {
    view! {
        <section class="admin-card" id="admin-subscription" aria-labelledby="admin-shop-title">
            <h2 id="admin-shop-title">{name}</h2>
            <h3>"Activar plan"</h3>
            <p>"La activación empieza de inmediato y sustituye cualquier período vigente."</p>
            <form on:submit=move |ev| {
                ev.prevent_default();
                if !panel.busy.get_untracked() && panel.verified_payment.get_untracked() {
                    panel.launch(panel.activate(shop));
                }
            }>
                <label for="admin-plan">"Plan por un mes"</label>
                <select id="admin-plan" prop:value=move || match panel.plan.get() {
                    PaidPlanCode::Pro => "PRO",
                    PaidPlanCode::Business => "BUSINESS",
                } on:change=move |ev| {
                    panel.plan.set(if event_target_value(&ev) == "BUSINESS" { PaidPlanCode::Business } else { PaidPlanCode::Pro });
                    panel.verified_payment.set(false);
                    panel.key.set(Uuid::new_v4());
                } disabled=move || panel.busy.get()>
                    <option value="PRO">"PRO"</option>
                    <option value="BUSINESS">"BUSINESS"</option>
                </select>
                <label class="admin-confirm">
                    <input id="admin-paid" type="checkbox" prop:checked=move || panel.verified_payment.get()
                        on:change=move |ev| panel.verified_payment.set(event_target_checked(&ev))
                        disabled=move || panel.busy.get() />
                    "Confirmo que verifiqué el abono externo"
                </label>
                <button id="admin-activate" disabled=move || panel.busy.get() || !panel.verified_payment.get()>
                    {move || if matches!(panel.plan.get(), PaidPlanCode::Pro) { "Activar PRO" } else { "Activar BUSINESS" }}
                </button>
            </form>
            <h3>"Historial de suscripción"</h3>
            <Show when=move || panel.periods.with(Vec::is_empty) && !panel.busy.get()><p>"Aún no hay períodos pagados."</p></Show>
            <ul class="admin-history" id="admin-history">
                {move || panel.periods.with(|periods| periods.iter().map(|period| {
                    let starts = period.starts_at.clone();
                    let ends = period.ends_at.clone();
                    view! {
                        <li>
                            <strong>{period.plan_code.clone()}</strong>
                            <p>"Inicio " <time datetime=starts.clone()>{lima_time(&starts)}</time><br/>
                                "Fin " <time datetime=ends.clone()>{lima_time(&ends)}</time> " (Lima)"</p>
                            {period.operator_id.map(|id| view! { <p>"Operador " <code>{id.to_string()}</code></p> })}
                            {period.request_id.map(|id| view! { <p>"Solicitud " <code>{id.to_string()}</code></p> })}
                        </li>
                    }
                }).collect_view())}
            </ul>
            <Show when=move || panel.period_cursor.with(Option::is_some)>
                <button type="button" class="admin-secondary" disabled=move || panel.busy.get()
                    on:click=move |_| panel.launch(panel.load_history(shop, panel.period_cursor.get_untracked()))>"Más períodos"</button>
            </Show>
        </section>
    }
}
