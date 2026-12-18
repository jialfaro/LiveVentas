use super::*;

#[derive(Clone, Copy)]
struct InventoryState {
    work: Workspace,
    applied: RwSignal<(String, bool)>,
    list: RwSignal<Option<VariantList>>,
}

impl InventoryState {
    async fn load(self, more: bool) -> Result<(), String> {
        let (query, active) = self.applied.get_untracked();
        let mut path = format!("/variants?q={}&active={active}", query_value(&query));
        if more {
            let cursor = self
                .list
                .with_untracked(|list| list.as_ref().and_then(|list| list.next_cursor.clone()));
            let Some(cursor) = cursor else {
                return Ok(());
            };
            path.push_str(&format!("&cursor={}", query_value(&cursor)));
        }
        let value = self.work.get(&path).await?;
        let page: VariantList =
            serde_json::from_value(value).map_err(|_| "No se pudo leer el catálogo")?;
        self.list.try_update(|list| {
            if more {
                if let Some(list) = list {
                    list.items.extend(page.items);
                    list.next_cursor = page.next_cursor;
                    list.active_variants = page.active_variants;
                    list.max_variants = page.max_variants;
                }
            } else {
                *list = Some(page);
            }
        });
        Ok(())
    }
}

#[component]
pub(crate) fn CatalogPanel(work: Workspace, owner: bool) -> impl IntoView {
    let state = InventoryState {
        work,
        applied: RwSignal::new((String::new(), true)),
        list: RwSignal::new(None),
    };
    let query = RwSignal::new(String::new());
    let inactive = RwSignal::new(false);
    let details = RwSignal::new(None::<(Uuid, String)>);
    let target = RwSignal::new(None::<(Uuid, String)>);
    let price_target = RwSignal::new(None::<(Uuid, String, i64)>);
    let editor = NodeRef::<leptos::html::Div>::new();
    let quota_full = move || {
        state.list.with(|page| {
            page.as_ref()
                .is_none_or(|p| p.active_variants >= i64::from(p.max_variants))
        })
    };
    Effect::new(move |_| work.run(state.load(false)));

    let search = move |event: web_sys::SubmitEvent| {
        event.prevent_default();
        if work.busy.get_untracked() {
            return;
        }
        state
            .applied
            .set((query.get_untracked(), !inactive.get_untracked()));
        state.list.set(None);
        work.run(state.load(false));
    };
    view! {
        <h1>"Catálogo"</h1>
        <Feedback work />
        <p id="variant-quota">{move || state.list.with(|p| p.as_ref().map(|p|
            format!("{} de {} variantes activas", p.active_variants, p.max_variants)).unwrap_or_default())}</p>
        <form class="commerce-search" on:submit=search>
            <label for="variant-query">"Buscar por SKU o nombre"</label>
            <input id="variant-query" type="search" maxlength="120" on:input=move |ev| query.set(event_target_value(&ev))/>
            <label class="check"><input id="include-inactive" type="checkbox"
                on:change=move |event| inactive.set(event_target_checked(&event)) />"Ver desactivadas"</label>
            <button id="search-variants" disabled=move || work.busy.get()>"Buscar"</button>
        </form>
        <div class=if owner { "catalog-layout with-editor" } else { "catalog-layout" }>
        <div class="catalog-list">
        <Show when=move || state.list.with(|page| page.as_ref().is_some_and(|p| p.items.is_empty()))>
            <p id="empty-catalog">"No hay variantes para esta búsqueda."</p>
        </Show>
        <ul class="commerce-results" id="variant-results">
            {move || state.list.with(|page| page.iter().flat_map(|p| &p.items).map(|item| {
                let id = item.id;
                let product = item.product_id;
                let active = item.active;
                let sku = item.sku.clone();
                let product_name = item.product_name.clone();
                let key = Uuid::new_v4();
                // Cierra sobre la clave hasta que se cargue el siguiente estado confirmado.
                let update = move |_| work.run(async move {
                    work.write("PATCH", &format!("/variants/{id}"), json!({"active":!active}), key).await?;
                    if work.busy.try_get_untracked().is_none() { return Ok(()); }
                    state.load(false).await?;
                    work.message.try_set(if active { "Variante desactivada".into() } else { "Variante reactivada".into() });
                    Ok(())
                });
                view! {
                    <li>
                        <h2>{item.product_name.clone()}</h2>
                        <p class="variant-sku">{item.sku.clone()}" · "{item.size.clone()}" · "{item.color.clone()}</p>
                        <dl class="stock-facts">
                            <div><dt>"Precio"</dt><dd>{price_text(item.price_minor)}</dd></div>
                            <div><dt>"Disponible"</dt><dd class="available-stock">{item.available}</dd></div>
                            <div><dt>"Físico"</dt><dd>{item.on_hand}</dd></div>
                            <div><dt>"Reservado"</dt><dd>{item.reserved}</dd></div>
                        </dl>
                        <div class="commerce-actions">
                            <button type="button" class="open-movements secondary" disabled=move || work.busy.get()
                                on:click=move |_| details.set(Some((id, sku.clone())))>"Ver movimientos"</button>
                            {owner.then(|| view! {
                                <button type="button" class="variant-toggle secondary" on:click=update
                                    disabled=move || work.busy.get() || (!active && quota_full())>
                                    {if active { "Desactivar" } else { "Reactivar" }}
                                </button>
                                <button type="button" class="secondary add-variant" disabled=move || work.busy.get() || quota_full()
                                    on:click=move |_| {
                                        target.set(Some((product, product_name.clone())));
                                        if let Some(form) = editor.get_untracked() { let _ = form.focus(); }
                                    }>"Agregar variante"</button>
                                <button type="button" class="secondary edit-variant-price"
                                    disabled=move || work.busy.get()
                                    on:click={
                                        let selected_sku = item.sku.clone();
                                        let current = item.price_minor;
                                        move |_| price_target.set(Some((id, selected_sku.clone(), current)))
                                    }>"Cambiar precio"</button>
                            })}
                        </div>
                    </li>
                }
            }).collect_view())}
        </ul>
        <Show when=move || state.list.with(|p| p.as_ref().is_some_and(|p| p.next_cursor.is_some()))>
            <button disabled=move || work.busy.get() on:click=move |_| work.run(state.load(true))>"Ver más variantes"</button>
        </Show>
        </div>
        <Show when=move || owner>
            <div class="catalog-editor" tabindex="-1" node_ref=editor>
                <For each=move || price_target.get() key=|(id, _, _)| *id
                    children=move |(id, sku, current)| view! {
                        <PriceEditor state id sku current close=Callback::new(move |()| price_target.set(None)) />
                    }/>
                <VariantForm state target />
            </div>
        </Show>
        </div>
        <For each=move || details.get() key=|(id, _)| *id children=move |(id, sku)| view! {
            <Movements state id sku owner close=Callback::new(move |()| details.set(None)) />
        }/>
    }
}

#[component]
fn PriceEditor(
    state: InventoryState,
    id: Uuid,
    sku: String,
    current: i64,
    close: Callback<()>,
) -> impl IntoView {
    let work = state.work;
    let amount = RwSignal::new(String::new());
    let key = RwSignal::new(Uuid::new_v4());
    let heading = NodeRef::<leptos::html::H2>::new();
    Effect::new(move |_| {
        if let Some(node) = heading.get() {
            let _ = node.focus();
        }
    });
    let save = move |event: web_sys::SubmitEvent| {
        event.prevent_default();
        let Some(cents) = parse_price(&amount.get_untracked()) else {
            work.message
                .set("Ingresa un precio válido en soles, con hasta dos decimales.".into());
            return;
        };
        if cents == current {
            work.message
                .set("Ingresa un precio distinto del que se muestra.".into());
            return;
        }
        let key = key.get_untracked();
        work.run(async move {
            let payload = serde_json::to_value(SetVariantPriceRequest { price_minor: cents })
                .map_err(|_| "Solicitud inválida")?;
            let data = work
                .write("PATCH", &format!("/variants/{id}/price"), payload, key)
                .await?;
            let result: VariantPriceChangeResponse =
                serde_json::from_value(data).map_err(|_| "Respuesta inesperada del servicio")?;
            if work.busy.try_get_untracked().is_none() {
                return Ok(());
            }
            close.run(());
            let message = if state.load(false).await.is_ok() {
                format!(
                    "Precio guardado de {} a {}.",
                    price_text(result.previous_price_minor),
                    price_text(result.price_minor)
                )
            } else {
                "Precio guardado. Actualiza la búsqueda para consultar el catálogo.".into()
            };
            work.message.try_set(message);
            Ok(())
        });
    };
    view! {
        <section class="commerce-form" id="variant-price-editor" aria-labelledby="variant-price-title">
            <h2 id="variant-price-title" tabindex="-1" node_ref=heading>"Cambiar precio de "{sku}</h2>
            <p>"Precio actual "{price_text(current)}". El cambio aplica a pedidos nuevos."</p>
            <form on:submit=save>
                <fieldset disabled=move || work.busy.get()>
                    <label for="new-variant-price">"Nuevo precio en soles"</label>
                    <input id="new-variant-price" inputmode="decimal" required maxlength="20"
                        prop:value=move || amount.get()
                        on:input=move |event| change(amount, key, event) />
                    <div class="commerce-actions">
                        <button id="save-variant-price">"Guardar precio"</button>
                        <button type="button" class="secondary" on:click=move |_| close.run(())>"Cerrar"</button>
                    </div>
                </fieldset>
            </form>
        </section>
    }
}

#[component]
fn VariantForm(state: InventoryState, target: RwSignal<Option<(Uuid, String)>>) -> impl IntoView {
    let work = state.work;
    let name = RwSignal::new(String::new());
    let sku = RwSignal::new(String::new());
    let size = RwSignal::new(String::new());
    let color = RwSignal::new(String::new());
    let price = RwSignal::new(String::new());
    let key = RwSignal::new(Uuid::new_v4());
    Effect::new(move |_| {
        target.track();
        key.set(Uuid::new_v4());
    });
    let form_disabled = move || {
        work.busy.get()
            || state.list.with(|page| {
                page.as_ref()
                    .is_none_or(|p| p.active_variants >= i64::from(p.max_variants))
            })
    };
    let submit = move |event: web_sys::SubmitEvent| {
        event.prevent_default();
        if form_disabled() {
            return;
        }
        let Some(price_minor) = parse_price(&price.get_untracked()) else {
            work.message
                .set("Ingresa el precio en soles con hasta dos decimales.".into());
            return;
        };
        let variant = json!({"sku":sku.get_untracked(),"size":size.get_untracked(),
                             "color":color.get_untracked(),"price_minor":price_minor});
        let (path, payload) = match target.get_untracked() {
            Some((id, _)) => (format!("/products/{id}/variants"), variant),
            None => (
                "/products".into(),
                json!({"name":name.get_untracked(),"variant":variant}),
            ),
        };
        let request_key = key.get_untracked();
        work.run(async move {
            work.write("POST", &path, payload, request_key).await?;
            key.try_set(Uuid::new_v4());
            for signal in [name, sku, size, color, price] {
                signal.try_set(String::new());
            }
            target.try_set(None);
            if work.busy.try_get_untracked().is_none() {
                return Ok(());
            }
            state.load(false).await?;
            work.message.try_set("Variante guardada".into());
            Ok(())
        });
    };
    view! {
        <section class="commerce-form">
            <h2>{move || target.with(|t| t.as_ref().map(|(_, name)| format!("Agregar variante a {name}")).unwrap_or_else(||"Nuevo producto".into()))}</h2>
            <Show when=move || target.with(Option::is_some)>
                <button class="secondary" type="button" on:click=move |_| target.set(None)>"Volver a nuevo producto"</button>
            </Show>
            <form on:submit=submit aria-label="Registro de variante">
                <fieldset disabled=form_disabled>
                    <Show when=move || target.with(Option::is_none)>
                        <label for="product-name">"Nombre del producto"</label><input id="product-name" required maxlength="120" prop:value=move || name.get() on:input=move |ev| change(name,key,ev)/>
                    </Show>
                    <label for="variant-sku">"SKU"</label><input id="variant-sku" required maxlength="64" prop:value=move || sku.get() on:input=move |ev| change(sku,key,ev)/>
                    <label for="variant-size">"Talla"</label><input id="variant-size" required maxlength="40" prop:value=move || size.get() on:input=move |ev| change(size,key,ev)/>
                    <label for="variant-color">"Color"</label><input id="variant-color" required maxlength="40" prop:value=move || color.get() on:input=move |ev| change(color,key,ev)/>
                    <label for="variant-price">"Precio (S/)"</label><input id="variant-price" required inputmode="decimal" maxlength="23" prop:value=move || price.get() on:input=move |ev| change(price,key,ev)/>
                    <button id="save-variant">"Guardar variante"</button>
                </fieldset>
            </form>
            <Show when=move || state.list.with(|page| page.as_ref().is_some_and(|p| p.active_variants >= i64::from(p.max_variants)))>
                <p>"Llegaste al límite del plan. Desactiva una variante para liberar un cupo."</p>
            </Show>
        </section>
    }
}

#[derive(Clone, Copy)]
struct History {
    work: Workspace,
    variant: Uuid,
    page: RwSignal<Option<MovementList>>,
}

impl History {
    async fn load(self, more: bool) -> Result<(), String> {
        let mut path = format!("/variants/{}/movements", self.variant);
        if more {
            let cursor = self
                .page
                .with_untracked(|page| page.as_ref().and_then(|page| page.next_cursor.clone()));
            let Some(cursor) = cursor else {
                return Ok(());
            };
            path.push_str(&format!("?cursor={}", query_value(&cursor)));
        }
        let value = self.work.get(&path).await?;
        let page: MovementList =
            serde_json::from_value(value).map_err(|_| "No se pudieron leer los movimientos")?;
        self.page.try_update(|existing| {
            if more {
                if let Some(existing) = existing {
                    existing.items.extend(page.items);
                    existing.next_cursor = page.next_cursor;
                }
            } else {
                *existing = Some(page);
            }
        });
        Ok(())
    }
}

#[component]
fn Movements(
    state: InventoryState,
    id: Uuid,
    sku: String,
    owner: bool,
    close: Callback<()>,
) -> impl IntoView {
    let work = state.work;
    let history = History {
        work,
        variant: id,
        page: RwSignal::new(None),
    };
    let delta = RwSignal::new(String::new());
    let reason = RwSignal::new(String::new());
    let key = RwSignal::new(Uuid::new_v4());
    Effect::new(move |_| work.run(history.load(false)));
    let heading = NodeRef::<leptos::html::H2>::new();
    heading.on_load(|element| {
        let _ = element.focus();
    });
    let submit = move |event: web_sys::SubmitEvent| {
        event.prevent_default();
        if work.busy.get_untracked() {
            return;
        }
        let Ok(delta_on_hand) = delta.get_untracked().trim().parse::<i64>() else {
            work.message
                .set("Ingresa un ajuste en unidades enteras.".into());
            return;
        };
        let body = json!({"delta_on_hand":delta_on_hand, "reason":reason.get_untracked()});
        let request_key = key.get_untracked();
        work.run(async move {
            work.write(
                "POST",
                &format!("/variants/{id}/adjustments"),
                body,
                request_key,
            )
            .await?;
            key.try_set(Uuid::new_v4());
            delta.try_set(String::new());
            reason.try_set(String::new());
            if work.busy.try_get_untracked().is_none() {
                return Ok(());
            }
            state.load(false).await?;
            if history.page.try_with_untracked(|_| ()).is_some() {
                history.load(false).await?;
            }
            work.message.try_set("Stock actualizado".into());
            Ok(())
        });
    };
    view! {
        <section class="commerce-form" id="stock-details">
            <h2 tabindex="-1" node_ref=heading>"Movimientos de "{sku}</h2>
            <button class="secondary" type="button" disabled=move || work.busy.get() on:click=move |_|close.run(())>"Cerrar movimientos"</button>
            <Show when=move || owner && state.list.with(|list| list.as_ref().is_some_and(|p| p.items.iter().any(|v| v.id == id && v.active)))>
                <form aria-label="Ajustar stock" on:submit=submit>
                    <fieldset disabled=move || work.busy.get()>
                        <label for="stock-delta">"Variación en unidades (ej. −2 o 5)"</label>
                        <input id="stock-delta" required maxlength="20" prop:value=move || delta.get() on:input=move |ev| change(delta,key,ev)/>
                        <label for="stock-reason">"Motivo del ajuste"</label>
                        <input id="stock-reason" required maxlength="200" prop:value=move || reason.get() on:input=move |ev| change(reason,key,ev)/>
                        <button id="save-adjustment">"Guardar ajuste"</button>
                    </fieldset>
                </form>
            </Show>
            <Show when=move || history.page.with(|p| p.as_ref().is_some_and(|p| p.items.is_empty()))><p>"Aún no hay movimientos."</p></Show>
            <ul class="commerce-results" id="movement-results">{move || history.page.with(|page| page.iter().flat_map(|p| &p.items).map(|row| {
                view! { <li>
                    <strong>{format!("{:+} unidades", row.delta_on_hand)}</strong>
                    <p>{row.reason.clone()}</p>
                    <p>{format!("Físico {} · reservado {}", row.resulting_on_hand, row.resulting_reserved)}</p>
                    <p>"Operador "<code>{row.actor_id.to_string()}</code>" · "<time datetime=row.created_at.clone()>{row.created_at.clone()}</time></p>
                </li> }
            }).collect_view())}</ul>
            <Show when=move || history.page.with(|p| p.as_ref().is_some_and(|p| p.next_cursor.is_some()))>
                <button disabled=move || work.busy.get() on:click=move |_| work.run(history.load(true))>"Ver más movimientos"</button>
            </Show>
        </section>
    }
}
