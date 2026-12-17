use super::*;
use liveventas_contracts::live::{CloseLiveRequest, LiveList, LiveResponse, StartLiveRequest};

#[derive(Clone, Copy)]
struct LivesState {
    work: Workspace,
    list: RwSignal<Option<LiveList>>,
    open: RwSignal<bool>,
}
impl LivesState {
    async fn load(self, cursor: Option<String>) -> Result<(), String> {
        let mut path = format!("/live-sessions?open={}", self.open.get_untracked());
        with_cursor(&mut path, cursor.as_deref());
        let page: LiveList = read(self.work, &path).await?;
        self.list.try_update(|list| {
            if let Some(previous) = list.as_mut().filter(|_| cursor.is_some()) {
                previous.items.extend(page.items);
                previous.next_cursor = page.next_cursor;
            } else {
                *list = Some(page);
            }
        });
        Ok(())
    }

    fn next(self) -> Option<String> {
        self.list
            .with_untracked(|list| list.as_ref()?.next_cursor.clone())
    }
}

#[component]
pub(super) fn Lives(
    work: Workspace,
    page: RwSignal<View>,
    active_live: RwSignal<Option<LiveChoice>>,
) -> impl IntoView {
    let state = LivesState {
        work,
        list: RwSignal::new(None),
        open: RwSignal::new(true),
    };
    let label = RwSignal::new(String::new());
    let channel = RwSignal::new("TIKTOK".to_string());
    let starting = Intent::new();
    let closing = Intent::new();

    Effect::new(move |_| {
        if page.get() == View::Lives {
            work.run(state.load(None));
        }
    });

    let start = move |event: web_sys::SubmitEvent| {
        event.prevent_default();
        let name = label.get_untracked().trim().to_owned();
        if name.is_empty() {
            work.message
                .set("Ingresa el nombre de la transmisión.".into());
            return;
        }
        let channel = channel.get_untracked();
        work.run(async move {
            let created: LiveResponse = starting
                .send(
                    work,
                    "/live-sessions",
                    StartLiveRequest {
                        channel,
                        label: name,
                    },
                )
                .await?;
            label.try_set(String::new());
            state.open.try_set(true);
            if state.open.try_get_untracked().is_none() {
                return Ok(());
            }
            let result = state.load(None).await;
            work.message.try_set(if result.is_ok() {
                format!("Transmisión iniciada · {}", created.label)
            } else {
                "Transmisión iniciada. Actualiza la lista para verla.".into()
            });
            Ok(())
        });
    };
    view! {
        <h2 id="live-title">"Transmisiones"</h2>
        <div class="sales-columns">
            <section class="commerce-form">
                <h3>"Iniciar transmisión"</h3>
                <form on:submit=start>
                    <fieldset disabled=move || work.busy.get()>
                        <label for="live-name">"Nombre"</label>
                        <input id="live-name" required maxlength="120" prop:value=move || label.get()
                            on:input=move |ev| label.set(event_target_value(&ev))/>
                        <label for="live-channel">"Canal"</label>
                        <select id="live-channel" prop:value=move || channel.get()
                            on:change=move |ev| channel.set(event_target_value(&ev))>
                            <option value="TIKTOK">"TikTok"</option>
                            <option value="INSTAGRAM">"Instagram"</option>
                            <option value="WHATSAPP">"WhatsApp"</option>
                        </select>
                        <button id="start-live">"Iniciar transmisión"</button>
                    </fieldset>
                </form>
            </section>
            <section class="commerce-form">
                <h3>"Sesiones de la tienda"</h3>
                <div class="sales-tools">
                    <label for="live-filter">"Estado"</label>
                    <select id="live-filter" prop:value=move || if state.open.get() { "open" } else { "closed" }
                        disabled=move || work.busy.get()
                        on:change=move |ev| {
                            state.open.set(event_target_value(&ev)=="open");
                            state.list.set(None);
                            work.run(state.load(None));
                        }>
                        <option value="open">"Abiertas"</option>
                        <option value="closed">"Cerradas"</option>
                    </select>
                    <button class="secondary" disabled=move || work.busy.get()
                        type="button" on:click=move |_| work.run(state.load(None))>"Actualizar"</button>
                </div>
                <Show when=move || state.list.with(|list| list.as_ref().is_some_and(|list| list.items.is_empty()))>
                    <p id="empty-live">{move || if state.open.get() { "Aún no hay transmisiones abiertas." } else { "Aún no hay transmisiones cerradas." }}</p>
                </Show>
                <ul class="sales-rows" id="live-results">
                    {move || state.list.with(|list| list.iter().flat_map(|list| &list.items).map(|live| {
                        let id = live.id;
                        let label = live.label.clone();
                        let name = label.clone();
                        let opened = lima_time(&live.started_at);
                        let channel = channel_name(&live.channel).to_owned();
                        let closed = live.closed_at.as_deref().map(lima_time);
                        let actions = closed.is_none().then(|| view! {
                            <div class="commerce-actions">
                                <button type="button" class="use-live secondary" disabled=move || work.busy.get()
                                    on:click=move |_| {
                                        active_live.set(Some(LiveChoice { id, label: label.clone(), closed: false }));
                                        work.message.set(String::new());
                                        page.set(View::Checkout);
                                    }>"Vender en esta transmisión"</button>
                                <button type="button" class="close-live secondary" disabled=move || work.busy.get()
                                    on:click=move |_| work.run(async move {
                                        let _: LiveResponse = closing.send(work, &format!("/live-sessions/{id}/close"), CloseLiveRequest {}).await?;
                                        active_live.try_update(|choice| {
                                            if let Some(choice) = choice.as_mut().filter(|choice| choice.id == id) {
                                                choice.closed = true;
                                            }
                                        });
                                        if state.open.try_get_untracked().is_none() {
                                            return Ok(());
                                        }
                                        let refreshed = state.load(None).await.is_ok();
                                        work.message.try_set(if refreshed {
                                            "Transmisión cerrada".into()
                                        } else {
                                            "Transmisión cerrada. Actualiza la lista.".into()
                                        });
                                        Ok(())
                                    })>"Cerrar transmisión"</button>
                            </div>
                        });
                        view! {
                            <li>
                                <strong>{name}</strong><p>{channel}" · Inicio "{opened}</p>
                                {closed.map(|date| view! { <p>"Cierre "{date}</p> })}
                                {actions}
                            </li>
                        }
                    }).collect_view())}
                </ul>
                <Show when=move || state.list.with(|list| list.as_ref().is_some_and(|list| list.next_cursor.is_some()))>
                    <button class="secondary" disabled=move || work.busy.get() type="button"
                        on:click=move |_| work.run(state.load(state.next()))>"Ver más transmisiones"</button>
                </Show>
            </section>
        </div>
    }
}
