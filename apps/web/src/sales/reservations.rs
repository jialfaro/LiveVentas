use super::*;
use liveventas_contracts::{
    reservations::{RefundList, ReservationList, ReservationResponse},
    sales::PaymentList,
};

mod detail;
mod settings;

use detail::ReservationDetail;
use settings::{load_ttl, ReservationSettings};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Held,
    Review,
    Expired,
    Confirmed,
    Cancelled,
}

impl Filter {
    const OPTIONS: [Self; 6] = [
        Self::All,
        Self::Held,
        Self::Review,
        Self::Expired,
        Self::Confirmed,
        Self::Cancelled,
    ];

    fn value(self) -> &'static str {
        match self {
            Self::All => "",
            Self::Held => "HELD",
            Self::Review => "REVIEW_REQUIRED",
            Self::Expired => "EXPIRED",
            Self::Confirmed => "CONFIRMED",
            Self::Cancelled => "CANCELLED",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::All => "Todas",
            Self::Held => "Activas",
            Self::Review => "En revisión",
            Self::Expired => "Vencidas sin abono",
            Self::Confirmed => "Confirmadas",
            Self::Cancelled => "Canceladas",
        }
    }
}

fn status_label(status: &str) -> &str {
    match status {
        "HELD" => "Activa",
        "REVIEW_REQUIRED" => "En revisión",
        "EXPIRED" => "Vencida sin abono",
        "CONFIRMED" => "Confirmada",
        "CANCELLED" => "Cancelada",
        _ => status,
    }
}

#[derive(Clone, Copy)]
pub(super) struct ReservationsState {
    work: Workspace,
    filter: RwSignal<Filter>,
    results: RwSignal<Option<ReservationList>>,
    selected: RwSignal<Option<Uuid>>,
    detail: RwSignal<Option<ReservationData>>,
}

struct ReservationData {
    reservation: ReservationResponse,
    receipts: PaymentList,
    refunds: RefundList,
}

impl ReservationsState {
    pub(super) fn new(work: Workspace) -> Self {
        Self {
            work,
            filter: RwSignal::new(Filter::All),
            results: RwSignal::new(None),
            selected: RwSignal::new(None),
            detail: RwSignal::new(None),
        }
    }

    pub(super) fn open_created(self, id: Uuid) {
        self.filter.set(Filter::All);
        self.results.set(None);
        self.select(id);
    }

    fn select(self, id: Uuid) {
        if self.selected.get_untracked() != Some(id) {
            self.selected.set(Some(id));
            self.detail.set(None);
        }
    }

    async fn list(self, cursor: Option<String>) -> Result<(), String> {
        let mut path = "/orders?kind=RESERVATION".to_owned();
        let status = self.filter.get_untracked().value();
        if !status.is_empty() {
            path.push_str("&status=");
            path.push_str(status);
        }
        with_cursor(&mut path, cursor.as_deref());
        let loaded: ReservationList = read(self.work, &path).await?;
        self.results.try_update(|state| {
            if let Some(current) = state.as_mut().filter(|_| cursor.is_some()) {
                current.items.extend(loaded.items);
                current.next_cursor = loaded.next_cursor;
                current.quota = loaded.quota;
            } else {
                *state = Some(loaded);
            }
        });
        Ok(())
    }

    async fn open(self, id: Uuid) -> Result<(), String> {
        let path = format!("/orders/{id}");
        let reservation: ReservationResponse =
            read(self.work, &format!("{path}?kind=RESERVATION")).await?;
        let receipts = read(self.work, &format!("{path}/payments")).await?;
        let refunds = read(self.work, &format!("{path}/refunds")).await?;
        if self.selected.try_get_untracked() == Some(Some(id)) {
            self.update_row(&reservation);
            self.detail.try_set(Some(ReservationData {
                reservation,
                receipts,
                refunds,
            }));
        }
        Ok(())
    }

    fn update_row(self, value: &ReservationResponse) {
        let order = &value.order.order;
        let status = self.filter.get_untracked().value();
        self.results.try_update(|current| {
            let Some(page) = current else {
                return;
            };
            if !status.is_empty() && status != order.commercial_status {
                page.items.retain(|row| row.order.id != order.id);
            } else if let Some(row) = page.items.iter_mut().find(|row| row.order.id == order.id) {
                row.order
                    .commercial_status
                    .clone_from(&order.commercial_status);
                row.order.net_paid_minor = order.net_paid_minor;
                row.order.balance_minor = order.balance_minor;
            }
        });
    }

    async fn refresh(self, ttl: RwSignal<Option<i32>>) -> Result<(), String> {
        let settings = load_ttl(self.work, ttl).await;
        self.list(None).await?;
        if let Some(Some(id)) = self.selected.try_get_untracked() {
            self.open(id).await?;
        }
        settings
    }

    async fn after_write(
        self,
        id: Uuid,
        outcome: Result<(), String>,
        message: &str,
    ) -> Result<(), String> {
        // Un rechazo por vencimiento también puede haber cambiado el estado.
        let loaded = self.open(id).await;
        if loaded.is_err() {
            self.detail.try_set(None);
        }
        let listed = self.list(None).await;
        if listed.is_err() {
            self.results.try_set(None);
        }
        outcome?;
        if loaded.is_ok() && listed.is_ok() {
            self.work.message.try_set(message.into());
        } else {
            self.work.message.try_set(format!(
                "{message} Actualiza las reservas para ver el estado vigente."
            ));
        }
        Ok(())
    }
}

#[component]
pub(super) fn Reservations(
    state: ReservationsState,
    page: RwSignal<View>,
    orders: OrdersState,
    owner: bool,
) -> impl IntoView {
    let work = state.work;
    let ttl = RwSignal::new(None);
    Effect::new(move |_| {
        if page.get() == View::Reservations {
            work.run(state.refresh(ttl));
        }
    });

    view! {
        <div class="sales-tools">
            <h2 id="reservations-title">"Reservas"</h2>
            <button type="button" class="secondary" disabled=move || work.busy.get()
                on:click=move |_| work.run(state.refresh(ttl))>"Actualizar reservas"</button>
        </div>
        <ReservationSettings work ttl owner />
        <div class="sales-columns">
            <section class="commerce-form" aria-label="Lista de reservas">
                <label for="reservation-filter">"Estado"</label>
                <select id="reservation-filter" disabled=move || work.busy.get()
                    prop:value=move || state.filter.get().value()
                    on:change=move |ev| {
                        let value = event_target_value(&ev);
                        if let Some(filter) = Filter::OPTIONS.into_iter().find(|filter| filter.value()==value) {
                            state.filter.set(filter);
                            state.results.set(None);
                            work.run(state.list(None));
                        }
                    }>
                    {Filter::OPTIONS.into_iter().map(|filter| view! {
                        <option value=filter.value()>{filter.label()}</option>
                    }).collect_view()}
                </select>
                {move || state.results.with(|data| data.as_ref().map(|data| view! {
                    <p class="notice">{format!("{} de {} pedidos este mes", data.quota.used, data.quota.max_orders)}</p>
                    {data.items.is_empty().then(|| view! { <p id="empty-reservations">"No hay reservas en este estado."</p> })}
                }))}
                <ul id="reservation-results" class="sales-rows">
                    {move || state.results.with(|data| data.iter().flat_map(|data| &data.items).map(|row| {
                        let id = row.order.id;
                        let code = id.simple().to_string()[..8].to_owned();
                        let status = status_label(&row.order.commercial_status).to_owned();
                        let deadline = lima_time(&row.expires_at);
                        view! {
                            <li>
                                <strong>{format!("Reserva {code}")}</strong>
                                <p>{status}</p>
                                <p>"Vence "{deadline}</p>
                                <p>{price_text(row.order.total_minor)}" · Saldo "{price_text(row.order.balance_minor)}</p>
                                <button type="button" class="open-reservation secondary"
                                    aria-current=move || (state.selected.get()==Some(id)).then_some("true")
                                    aria-label=format!("Ver reserva {code}")
                                    disabled=move || work.busy.get()
                                    on:click=move |_| { state.select(id); work.run(state.open(id)); }>"Ver reserva"</button>
                            </li>
                        }
                    }).collect_view())}
                </ul>
                <Show when=move || state.results.with(|data| data.as_ref().is_some_and(|data| data.next_cursor.is_some()))>
                    <button type="button" class="secondary" disabled=move || work.busy.get()
                        on:click=move |_| {
                            let cursor = state.results.with_untracked(|data| data.as_ref()?.next_cursor.clone());
                            if cursor.is_some() { work.run(state.list(cursor)); }
                        }>"Ver más reservas"</button>
                </Show>
            </section>
            <ReservationDetail state page orders owner />
        </div>
    }
}
