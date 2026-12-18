use super::*;

const CHANNELS: [(&str, &str); 4] = [
    ("TIKTOK", "TikTok"),
    ("INSTAGRAM", "Instagram"),
    ("WHATSAPP", "WhatsApp"),
    ("MANUAL", "Manual"),
];

fn channel_label(value: &str) -> &str {
    CHANNELS
        .iter()
        .find(|(channel, _)| *channel == value)
        .map_or(value, |(_, label)| *label)
}

fn options() -> impl IntoView {
    CHANNELS
        .into_iter()
        .map(|(value, label)| view! { <option value=value>{label}</option> })
        .collect_view()
}

#[derive(Clone, Copy)]
struct CustomersState {
    work: Workspace,
    filter: RwSignal<(String, String)>,
    list: RwSignal<Option<CustomerList>>,
}

impl CustomersState {
    async fn load(self, more: bool) -> Result<(), String> {
        let (query, channel) = self.filter.get_untracked();
        let mut path = format!("/customers?q={}", query_value(&query));
        if !channel.is_empty() {
            path.push_str(&format!("&channel={}", query_value(&channel)));
        }
        if more {
            let cursor = self
                .list
                .with_untracked(|list| list.as_ref().and_then(|page| page.next_cursor.clone()));
            let Some(cursor) = cursor else {
                return Ok(());
            };
            path.push_str(&format!("&cursor={}", query_value(&cursor)));
        }
        let value = self.work.get(&path).await?;
        let page: CustomerList =
            serde_json::from_value(value).map_err(|_| "No se pudieron leer los clientes")?;
        self.list.try_update(|list| {
            if more {
                if let Some(list) = list {
                    list.items.extend(page.items);
                    list.next_cursor = page.next_cursor;
                }
            } else {
                *list = Some(page);
            }
        });
        Ok(())
    }
}

#[component]
pub(crate) fn CustomerPanel(work: Workspace) -> impl IntoView {
    let state = CustomersState {
        work,
        filter: RwSignal::new((String::new(), String::new())),
        list: RwSignal::new(None),
    };
    let query = RwSignal::new(String::new());
    let filter_channel = RwSignal::new(String::new());
    let alias = RwSignal::new(String::new());
    let channel = RwSignal::new("TIKTOK".to_owned());
    let name = RwSignal::new(String::new());
    let contact = RwSignal::new(String::new());
    let key = RwSignal::new(Uuid::new_v4());
    let duplicate = RwSignal::new(None::<CustomerResponse>);
    let selected = RwSignal::new(None::<CustomerResponse>);
    Effect::new(move |_| work.run(state.load(false)));

    let search = move |event: web_sys::SubmitEvent| {
        event.prevent_default();
        if work.busy.get_untracked() {
            return;
        }
        state
            .filter
            .set((query.get_untracked(), filter_channel.get_untracked()));
        state.list.set(None);
        work.run(state.load(false));
    };

    let submit = move |event: web_sys::SubmitEvent| {
        event.prevent_default();
        if work.busy.get_untracked() {
            return;
        }
        duplicate.set(None);
        let handle = alias.get_untracked();
        let channel = channel.get_untracked();
        let name_value = name.get_untracked();
        let contact_value = contact.get_untracked();
        let payload = json!({
            "channel":channel, "handle":handle,
            "name":(!name_value.trim().is_empty()).then_some(name_value),
            "contact":(!contact_value.trim().is_empty()).then_some(contact_value),
        });
        let request_key = key.get_untracked();
        work.run(async move {
            let path = format!("/v1/tenants/{}/customers", work.tenant);
            match work
                .client
                .call_response("POST", &path, Some(payload), Some(request_key.to_string()))
                .await
            {
                Ok(result) => {
                    let customer = serde_json::from_value::<CustomerResponse>(result)
                        .map_err(|_| "No se pudo leer el cliente guardado")?;
                    selected.try_set(Some(customer));
                    key.try_set(Uuid::new_v4());
                    for field in [alias, name, contact] {
                        field.try_set(String::new());
                    }
                    if work.busy.try_get_untracked().is_none() {
                        return Ok(());
                    }
                    state.load(false).await?;
                    work.message.try_set("Cliente registrado".into());
                    Ok(())
                }
                Err(error) if error.status == Some(409) => {
                    if work.busy.try_get_untracked().is_none() {
                        return Ok(());
                    }
                    let exact = work
                        .get(&format!(
                            "/customers?handle={}&channel={}&limit=1",
                            query_value(&handle),
                            query_value(&channel)
                        ))
                        .await?;
                    let mut result: CustomerList = serde_json::from_value(exact)
                        .map_err(|_| "No se pudo comprobar el alias")?;
                    duplicate.try_set(result.items.pop());
                    Err(error.message)
                }
                Err(error) => Err(error.message),
            }
        });
    };
    let reuse = move |_| {
        if let Some(customer) = duplicate.get_untracked() {
            selected.set(Some(customer));
            duplicate.set(None);
            for field in [alias, name, contact] {
                field.set(String::new());
            }
            key.set(Uuid::new_v4());
            work.message.set("Cliente existente seleccionado".into());
        }
    };

    view! {
        <h1>"Clientes"</h1>
        <Feedback work />
        {move || selected.get().map(|customer| view! {
            <section class="commerce-form" id="selected-customer">
                <h2>"Cliente seleccionado"</h2>
                <p><strong>{customer.handle}</strong>" · "{channel_label(&customer.channel).to_owned()}</p>
                {customer.name.map(|name| view! { <p>{name}</p> })}
                {customer.contact.map(|contact| view! { <p class="customer-contact">{contact}</p> })}
            </section>
        })}
        <form class="commerce-search" on:submit=search aria-label="Buscar clientes">
            <label for="customer-query">"Buscar por alias"</label><input id="customer-query" type="search" maxlength="120" on:input=move |ev| query.set(event_target_value(&ev))/>
            <label for="customer-filter-channel">"Filtrar por canal"</label>
            <select id="customer-filter-channel" on:change=move |ev|filter_channel.set(event_target_value(&ev))>
                <option value="">"Todos los canales"</option>{options()}
            </select>
            <button id="search-customers" disabled=move || work.busy.get()>"Buscar"</button>
        </form>
        <section class="commerce-form">
            <h2>"Nuevo cliente"</h2>
            <p id="customer-data-notice" class="notice">"Usa el alias con el que coordinas el pedido. Añade el nombre o el contacto solo si hace falta para atenderlo."</p>
            <form on:submit=submit>
                <fieldset aria-describedby="customer-data-notice" disabled=move || work.busy.get()>
                    <label for="customer-alias">"Alias"</label><input id="customer-alias" required maxlength="80" prop:value=move || alias.get() on:input=move |ev| {change(alias,key,ev); duplicate.set(None); }/>
                    <label for="customer-channel">"Canal"</label>
                    <select id="customer-channel" prop:value=move || channel.get() on:change=move |ev|{change(channel,key,ev); duplicate.set(None);}>{options()}</select>
                    <label for="customer-name">"Nombre (opcional)"</label><input id="customer-name" maxlength="120" prop:value=move || name.get() on:input=move |ev| change(name,key,ev)/>
                    <label for="customer-contact">"Contacto (opcional)"</label><input id="customer-contact" maxlength="80" prop:value=move || contact.get() on:input=move |ev| change(contact,key,ev)/>
                    <button id="save-customer">"Guardar cliente"</button>
                </fieldset>
            </form>
            <Show when=move || duplicate.with(Option::is_some)>
                <button type="button" id="reuse-customer" class="secondary" on:click=reuse>"Usar cliente existente"</button>
            </Show>
        </section>
        <Show when=move || state.list.with(|p|p.as_ref().is_some_and(|p|p.items.is_empty()))><p id="empty-customers">"No hay clientes para esta búsqueda."</p></Show>
        <ul class="commerce-results" id="customer-results">{move || state.list.with(|p|p.iter().flat_map(|p|&p.items).map(|customer| {
            let customer=customer.clone();
            view! { <li>
                <h2>{customer.handle.clone()}</h2>
                <p>{channel_label(&customer.channel).to_owned()}</p>
                <button class="secondary" type="button" on:click=move |_| selected.set(Some(customer.clone()))>"Seleccionar"</button>
            </li> }
        }).collect_view())}</ul>
        <Show when=move || state.list.with(|p|p.as_ref().is_some_and(|p| p.next_cursor.is_some()))>
            <button disabled=move || work.busy.get() on:click=move |_|work.run(state.load(true))>"Ver más clientes"</button>
        </Show>
    }
}
