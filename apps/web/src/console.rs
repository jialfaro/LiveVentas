//! UI CSR Rust. Solo DTO públicos y CSRF en memoria; nunca lee JWT o cookies.
use leptos::{prelude::*, wasm_bindgen::JsCast};
use leptos_router::hooks::{use_location, use_navigate};
use liveventas_contracts::{ErrorCode, QuotaUsageResponse, SubscriptionUsageResponse, TenantList};
use serde_json::{json, Value};
use wasm_bindgen_futures::JsFuture;

#[derive(Clone, Copy)]
pub(crate) struct Client {
    csrf: RwSignal<String>,
}
pub(crate) struct ClientError {
    pub status: Option<u16>,
    pub code: Option<ErrorCode>,
    pub message: String,
}
impl From<&str> for ClientError {
    fn from(message: &str) -> Self {
        Self {
            status: None,
            code: None,
            message: message.into(),
        }
    }
}
impl Client {
    pub(crate) fn new() -> Self {
        Self {
            csrf: RwSignal::new(String::new()),
        }
    }

    pub(crate) async fn call(
        self,
        method: &str,
        path: &str,
        body: Option<Value>,
        key: Option<String>,
    ) -> Result<Value, String> {
        self.call_response(method, path, body, key)
            .await
            .map_err(|error| error.message)
    }

    pub(crate) async fn call_response(
        self,
        method: &str,
        path: &str,
        body: Option<Value>,
        key: Option<String>,
    ) -> Result<Value, ClientError> {
        let response = self.fetch(method, path, body, key).await?;
        let text = JsFuture::from(response.text().map_err(|_| "Respuesta inesperada")?)
            .await
            .map_err(|_| "No se pudo leer la respuesta")?
            .as_string()
            .ok_or("Respuesta inesperada")?;
        let result: Value =
            serde_json::from_str(&text).map_err(|_| "Respuesta inesperada del servicio")?;
        if !response.ok() {
            return Err(ClientError {
                status: Some(response.status()),
                code: serde_json::from_value(result["code"].clone()).ok(),
                message: result["message"]
                    .as_str()
                    .unwrap_or("No se pudo completar la operación")
                    .into(),
            });
        }
        if let Some(token) = result["csrf_token"].as_str() {
            self.csrf.try_set(token.into());
        }
        Ok(result)
    }

    pub(crate) async fn fetch(
        self,
        method: &str,
        path: &str,
        body: Option<Value>,
        key: Option<String>,
    ) -> Result<web_sys::Response, ClientError> {
        let init = web_sys::RequestInit::new();
        init.set_method(method);
        init.set_credentials(web_sys::RequestCredentials::SameOrigin);
        if let Some(body) = body {
            init.set_body(&body.to_string().into());
        }
        let request = web_sys::Request::new_with_str_and_init(path, &init)
            .map_err(|_| "No se pudo preparar la solicitud")?;
        request
            .headers()
            .set("Content-Type", "application/json")
            .map_err(|_| "Error de solicitud")?;
        if method != "GET" {
            let token = self.csrf.try_get_untracked().ok_or("La vista cambió")?;
            request
                .headers()
                .set("X-CSRF-Token", &token)
                .map_err(|_| "Error de solicitud")?;
        }
        if let Some(key) = key {
            request
                .headers()
                .set("Idempotency-Key", &key)
                .map_err(|_| "Error de solicitud")?;
        }
        let window = web_sys::window().ok_or("Navegador no disponible")?;
        let response: web_sys::Response = JsFuture::from(window.fetch_with_request(&request))
            .await
            .map_err(|_| "No se pudo conectar. Revisa tu conexión e inténtalo nuevamente")?
            .dyn_into()
            .map_err(|_| "Respuesta inesperada")?;
        if let Ok(Some(token)) = response.headers().get("X-CSRF-Token") {
            self.csrf.try_set(token);
        }
        Ok(response)
    }
    pub(crate) async fn session(self) -> Result<Value, String> {
        self.session_response().await.map_err(|error| error.message)
    }

    pub(crate) async fn session_response(self) -> Result<Value, ClientError> {
        match self
            .call_response("GET", "/v1/auth/session", None, None)
            .await
        {
            Ok(session) => Ok(session),
            Err(error) if error.status == Some(401) => {
                self.call_response("POST", "/v1/auth/refresh", None, None)
                    .await?;
                self.call_response("GET", "/v1/auth/session", None, None)
                    .await
            }
            Err(error) => Err(error),
        }
    }
}

async fn read_subscription(
    client: Client,
    tenant: &str,
) -> Result<SubscriptionUsageResponse, String> {
    let data = client
        .call(
            "GET",
            &format!("/v1/tenants/{tenant}/subscription?include=usage"),
            None,
            None,
        )
        .await?;
    serde_json::from_value(data).map_err(|_| "No se pudo leer el plan de la tienda".into())
}

fn quota_text(quota: &QuotaUsageResponse) -> String {
    let usage = format!("{} de {}", quota.used, quota.limit);
    if quota.used > quota.limit {
        format!("{usage} · Límite superado")
    } else {
        usage
    }
}

#[component]
pub fn Console() -> impl IntoView {
    let location = use_location();
    let navigate = StoredValue::new_local(use_navigate());
    let client = Client::new();
    let busy = RwSignal::new(true);
    let authenticated = RwSignal::new(false);
    let message = RwSignal::new(String::new());
    let email = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let code = RwSignal::new(String::new());
    let registered = RwSignal::new(false);
    let name = RwSignal::new(String::new());
    let seller = RwSignal::new(String::new());
    let stores = RwSignal::new(Vec::<(String, String, String)>::new());
    let next = RwSignal::new(None::<String>);
    let selected = RwSignal::new(None::<(String, String, String)>);
    let subscription = RwSignal::new(None::<SubscriptionUsageResponse>);
    let owner = RwSignal::new(false);
    let my_id = RwSignal::new(String::new());
    let navigation_revision = RwSignal::new(0_u64);
    // Mantener clave al reintentar tras error de red; cambiarla al editar el body.
    let create_key = RwSignal::new(uuid::Uuid::new_v4().to_string());
    let member_key = RwSignal::new(uuid::Uuid::new_v4().to_string());
    Effect::new(move |_| {
        let path = location.pathname.get();
        let revision = navigation_revision.get_untracked() + 1;
        navigation_revision.set(revision);
        busy.set(true);
        message.set(String::new());
        selected.set(None);
        subscription.set(None);
        owner.set(false);
        leptos::task::spawn_local(async move {
            let current = || navigation_revision.try_get_untracked() == Some(revision);
            let session = client.session().await;
            if !current() {
                return;
            }
            match session {
                Ok(session) => {
                    let signed_in = session["authenticated"].as_bool().unwrap_or(false);
                    authenticated.set(signed_in);
                    my_id.set(session["user_id"].as_str().unwrap_or("").into());
                    if signed_in && path.starts_with("/tiendas/") {
                        let id = path.trim_start_matches("/tiendas/");
                        let tenant = client
                            .call("GET", &format!("/v1/tenants/{id}"), None, None)
                            .await;
                        if !current() {
                            return;
                        }
                        match tenant {
                            Ok(store) => {
                                let role = store["role"].as_str().unwrap_or("").to_owned();
                                owner.set(role == "OWNER");
                                selected.set(Some((
                                    id.into(),
                                    store["name"].as_str().unwrap_or("").into(),
                                    role,
                                )));
                                let plan = read_subscription(client, id).await;
                                if !current() {
                                    return;
                                }
                                match plan {
                                    Ok(plan) => subscription.set(Some(plan)),
                                    Err(error) => message.set(error),
                                }
                            }
                            Err(error) => {
                                selected.set(None);
                                message.set(error);
                            }
                        }
                    } else if signed_in && path == "/tiendas" {
                        let list = client.call("GET", "/v1/tenants", None, None).await;
                        if !current() {
                            return;
                        }
                        match list {
                            Ok(list) => {
                                stores.set(parse_stores(&list));
                                next.set(list["next_cursor"].as_str().map(str::to_owned));
                            }
                            Err(error) => message.set(error),
                        }
                    }
                }
                Err(error) => {
                    authenticated.set(false);
                    message.set(error);
                }
            }
            busy.set(false);
        });
    });

    let submit_auth = {
        move |event: web_sys::SubmitEvent| {
            event.prevent_default();
            if busy.get_untracked() {
                return;
            }
            busy.set(true);
            message.set(String::new());
            let signup = location.pathname.get_untracked() == "/registro";
            let confirm = signup && registered.get_untracked();
            let body = if confirm {
                json!({"email":email.get_untracked(),"code":code.get_untracked()})
            } else {
                json!({"email":email.get_untracked(),"password":password.get_untracked()})
            };
            password.set(String::new());
            leptos::task::spawn_local(async move {
                let path = if confirm {
                    "/v1/auth/confirm"
                } else if signup {
                    "/v1/auth/signup"
                } else {
                    "/v1/auth/login"
                };
                match client.call("POST", path, Some(body), None).await {
                    Ok(_) if signup && !confirm => {
                        registered.set(true);
                        message.set("Revisa tu correo e ingresa el código de confirmación".into());
                    }
                    Ok(_) => {
                        authenticated.set(true);
                        navigate.with_value(|go| go("/tiendas", Default::default()));
                    }
                    Err(error) => message.set(error),
                }
                busy.set(false);
            });
        }
    };
    let create = {
        move |event: web_sys::SubmitEvent| {
            event.prevent_default();
            if busy.get_untracked() {
                return;
            }
            busy.set(true);
            message.set(String::new());
            let body = json!({"name":name.get_untracked()});
            leptos::task::spawn_local(async move {
                match client
                    .call(
                        "POST",
                        "/v1/tenants",
                        Some(body),
                        Some(create_key.get_untracked()),
                    )
                    .await
                {
                    Ok(store) => {
                        create_key.set(uuid::Uuid::new_v4().to_string());
                        navigate.with_value(|go| {
                            go(
                                &format!("/tiendas/{}", store["id"].as_str().unwrap_or("")),
                                Default::default(),
                            )
                        });
                    }
                    Err(error) => message.set(error),
                }
                busy.set(false);
            });
        }
    };
    let add_seller = move |event: web_sys::SubmitEvent| {
        event.prevent_default();
        if busy.get_untracked() {
            return;
        }
        let Some((id, _, _)) = selected.get_untracked() else {
            return;
        };
        busy.set(true);
        message.set(String::new());
        let revision = navigation_revision.get_untracked();
        let body = json!({"user_id":seller.get_untracked()});
        leptos::task::spawn_local(async move {
            let added = client
                .call(
                    "POST",
                    &format!("/v1/tenants/{id}/memberships"),
                    Some(body),
                    Some(member_key.get_untracked()),
                )
                .await;
            if navigation_revision.try_get_untracked() != Some(revision) {
                return;
            }
            match added {
                Ok(_) => {
                    member_key.set(uuid::Uuid::new_v4().to_string());
                    seller.set(String::new());
                    let plan = read_subscription(client, &id).await;
                    if navigation_revision.try_get_untracked() != Some(revision) {
                        return;
                    }
                    match plan {
                        Ok(plan) => {
                            subscription.set(Some(plan));
                            message.set("Vendedor añadido".into());
                        }
                        Err(_) => {
                            subscription.set(None);
                            message.set("Vendedor añadido. Actualiza la tienda para consultar los cupos vigentes.".into());
                        }
                    }
                }
                Err(error) => message.set(error),
            }
            busy.set(false);
        });
    };
    let logout = {
        move |_| {
            if busy.get_untracked() {
                return;
            }
            busy.set(true);
            leptos::task::spawn_local(async move {
                match client.call("POST", "/v1/auth/logout", None, None).await {
                    Ok(_) => {
                        authenticated.set(false);
                        selected.set(None);
                        stores.set(Vec::new());
                        navigate.with_value(|go| go("/login", Default::default()));
                    }
                    Err(error) => {
                        authenticated.set(false);
                        message.set(error);
                    }
                }
                busy.set(false);
            });
        }
    };
    let load_more = move |_| {
        let Some(cursor) = next.get_untracked() else {
            return;
        };
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        leptos::task::spawn_local(async move {
            match client
                .call("GET", &format!("/v1/tenants?cursor={cursor}"), None, None)
                .await
            {
                Ok(list) => {
                    stores.update(|items| items.extend(parse_stores(&list)));
                    next.set(list["next_cursor"].as_str().map(str::to_owned));
                }
                Err(error) => message.set(error),
            }
            busy.set(false);
        });
    };
    view! {
        <main class="console" aria-busy=move || busy.get().to_string()>
            <header><a class="brand" href="/">"LiveVentas"</a>
                <nav aria-label="Navegación principal"><a href="/tiendas">"Mis tiendas"</a><a href="/onboarding">"Crear tienda"</a>
                    <Show when=move || authenticated.get() fallback=|| view! { <a href="/login">"Iniciar sesión"</a> }>
                        <button id="logout" disabled=move || busy.get() on:click=logout>"Cerrar sesión"</button>
                    </Show>
                </nav>
            </header>
            <p class="notice">"Desarrollo local · datos de prueba"</p>
            <p role="status" aria-live="polite" id="feedback">{move || if busy.get() { "Cargando…".into() } else { message.get() }}</p>
            <Show when=move || !authenticated.get() fallback=|| ()>
                <h1>{move || if location.pathname.get()=="/registro" { "Crear cuenta" } else { "Iniciar sesión" }}</h1>
                <Show when=move || location.pathname.get()=="/registro">
                    <p id="signup-data-notice" class="notice">"Usamos tu correo para confirmar la cuenta y permitirte iniciar sesión."</p>
                </Show>
                <form on:submit=submit_auth>
                    <label for="email">"Correo electrónico"</label><input id="email" type="email" autocomplete="email" required maxlength="254"
                        aria-describedby=move || (location.pathname.get()=="/registro").then_some("signup-data-notice")
                        prop:value=move || email.get() on:input=move |ev|email.set(event_target_value(&ev))/>
                    <Show when=move || !registered.get() fallback=move || view! {
                        <label for="confirm-code">"Código de confirmación"</label><input id="confirm-code" inputmode="numeric" autocomplete="one-time-code" minlength="6" maxlength="8" required prop:value=move || code.get() on:input=move |ev|code.set(event_target_value(&ev))/>
                    }>
                        <label for="password">"Contraseña (mínimo 12 caracteres)"</label><input id="password" type="password" autocomplete=move || if location.pathname.get()=="/registro" { "new-password" } else { "current-password" } minlength="12" maxlength="128" required prop:value=move || password.get() on:input=move |ev|password.set(event_target_value(&ev))/>
                    </Show>
                    <button id="auth-submit" type="submit" disabled=move || busy.get()>{move || if registered.get() { "Confirmar correo" } else if location.pathname.get()=="/registro" { "Registrarme" } else { "Ingresar" }}</button>
                </form>
                <p><a href="/registro">"Crear una cuenta"</a>" · "<a href="/login">"Ya tengo cuenta"</a></p>
            </Show>
            <Show when=move || authenticated.get()>
                <details><summary>"Mi identificador de usuario"</summary><p>"Compártelo con el propietario si necesitas acceso como vendedor: "<code>{move || my_id.get()}</code></p></details>
                <Show when=move || location.pathname.get()=="/onboarding">
                    <h1>"Crear tu tienda"</h1><p>"Empiezas en FREE con un miembro: tú como propietario."</p>
                    <form on:submit=create><label for="store-name">"Nombre de la tienda"</label><input id="store-name" required maxlength="80" prop:value=move || name.get() on:input=move |ev| { name.set(event_target_value(&ev)); create_key.set(uuid::Uuid::new_v4().to_string()); }/>
                    <button id="create-store" disabled=move || busy.get()>"Crear tienda"</button></form>
                </Show>
                <Show when=move || location.pathname.get()=="/tiendas">
                    <h1>"Mis tiendas"</h1><Show when=move || stores.get().is_empty()><p>"Aún no tienes tiendas. Crea la primera para comenzar."</p><a href="/onboarding">"Crear mi primera tienda"</a></Show>
                    <ul id="store-list">{move || stores.get().into_iter().map(|(id,name,role)|view! { <li><a href=format!("/tiendas/{id}")>{name}</a><span>{role_label(&role)}</span></li> }).collect_view()}</ul>
                    <Show when=move || next.get().is_some()><button disabled=move || busy.get() on:click=load_more>"Ver más tiendas"</button></Show>
                </Show>
                <Show when=move || location.pathname.get().starts_with("/tiendas/")>
                    <Show when=move || selected.get().is_some()>
                        <h1 id="selected-store">{move || selected.get().map(|(_,name,_)|name).unwrap_or_default()}</h1>
                        {move || selected.get().map(|(id, _, _)| view! {
                            <nav aria-label="Operaciones de tienda">
                                <a id="open-catalog" href=format!("/tiendas/{id}/catalogo")>"Catálogo"</a>
                                <a id="open-customers" href=format!("/tiendas/{id}/clientes")>"Clientes"</a>
                                <a id="open-sales" href=format!("/tiendas/{id}/ventas")>"Ventas"</a>
                            </nav>
                        })}
                        {move || subscription.with(|data| data.as_ref().map(|data| view! {
                            <section aria-labelledby="subscription-title">
                                <h2 id="subscription-title">"Plan y uso"</h2>
                                <p id="subscription-plan">{format!("Plan {} · {} al mes", data.plan_code, crate::catalog::price_text(data.price_minor))}</p>
                                <dl class="stock-facts">
                                    <div><dt>"Variantes activas"</dt><dd id="subscription-variants">{quota_text(&data.variants)}</dd></div>
                                    <div><dt>"Pedidos y reservas del mes en Lima"</dt><dd id="subscription-orders">{quota_text(&data.orders)}</dd></div>
                                    <div><dt>"Miembros activos"</dt><dd id="subscription-members">{quota_text(&data.members)}</dd></div>
                                </dl>
                            </section>
                        }))}
                        <p>"Tu rol: "{move || selected.get().map(|(_,_,role)|role_label(&role)).unwrap_or_default()}</p>
                        <Show when=move || owner.get()>
                            <h2>"Añadir vendedor"</h2><p>"Solo usuarios registrados, por UUID. No se envían invitaciones. FREE no tiene cupos adicionales."</p>
                            <form on:submit=add_seller><label for="seller-id">"UUID del usuario"</label><input id="seller-id" required minlength="36" maxlength="36" prop:value=move || seller.get() on:input=move |ev| { seller.set(event_target_value(&ev)); member_key.set(uuid::Uuid::new_v4().to_string()); }/>
                            <button disabled=move || busy.get() || subscription.with(|data|
                                data.as_ref().is_none_or(|plan| plan.members.remaining == 0))>"Añadir vendedor"</button></form>
                        </Show>
                    </Show>
                </Show>
            </Show>
        </main>
    }
}
fn role_label(role: &str) -> &'static str {
    if role == "OWNER" {
        "Propietario"
    } else {
        "Vendedor"
    }
}
fn parse_stores(value: &Value) -> Vec<(String, String, String)> {
    serde_json::from_value::<TenantList>(value.clone())
        .map(|list| {
            list.items
                .into_iter()
                .map(|item| (item.id.to_string(), item.name, item.role))
                .collect()
        })
        .unwrap_or_default()
}
