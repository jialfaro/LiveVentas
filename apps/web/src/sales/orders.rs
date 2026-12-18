use super::*;
use liveventas_contracts::sales::{
    ChangeFulfillmentRequest, FulfillmentEventResponse, FulfillmentHistory, OrderList, PaymentList,
    PaymentReceiptResponse, RecordPaymentRequest, SaleResponse,
};

#[derive(Clone, Copy)]
pub(super) struct OrdersState {
    work: Workspace,
    list: RwSignal<Option<OrderList>>,
    selected: RwSignal<Option<Uuid>>,
    details: RwSignal<Option<OrderDetails>>,
}

struct OrderDetails {
    sale: SaleResponse,
    receipts: PaymentList,
    history: FulfillmentHistory,
}

impl OrdersState {
    pub(super) fn new(work: Workspace) -> Self {
        Self {
            work,
            list: RwSignal::new(None),
            selected: RwSignal::new(None),
            details: RwSignal::new(None),
        }
    }

    pub(super) fn select(self, id: Uuid) {
        if self.selected.get_untracked() != Some(id) {
            self.details.set(None);
            self.selected.set(Some(id));
        }
    }

    async fn list(self, cursor: Option<String>) -> Result<(), String> {
        let mut path = "/orders".to_string();
        with_cursor(&mut path, cursor.as_deref());
        let page: OrderList = read(self.work, &path).await?;
        self.list.try_update(|current| {
            if let Some(previous) = current.as_mut().filter(|_| cursor.is_some()) {
                previous.items.extend(page.items);
                previous.next_cursor = page.next_cursor;
                previous.quota = page.quota;
            } else {
                *current = Some(page);
            }
        });
        Ok(())
    }

    fn order_page(self) -> Option<String> {
        self.list
            .with_untracked(|list| list.as_ref()?.next_cursor.clone())
    }

    async fn refresh(self) -> Result<(), String> {
        self.list(None).await?;
        if let Some(Some(id)) = self.selected.try_get_untracked() {
            self.detail(id).await?;
        }
        Ok(())
    }

    async fn detail(self, id: Uuid) -> Result<(), String> {
        let path = format!("/orders/{id}");
        let sale: SaleResponse = read(self.work, &path).await?;
        let receipts = read(self.work, &format!("{path}/payments")).await?;
        let history = read(self.work, &format!("{path}/fulfillment")).await?;
        self.list.try_update(|list| {
            if let Some(row) = list
                .as_mut()
                .and_then(|list| list.items.iter_mut().find(|row| row.id == id))
            {
                row.net_paid_minor = sale.order.net_paid_minor;
                row.balance_minor = sale.order.balance_minor;
                row.fulfillment_status
                    .clone_from(&sale.order.fulfillment_status);
            }
        });
        self.details.try_set(Some(OrderDetails {
            sale,
            receipts,
            history,
        }));
        Ok(())
    }

    async fn more_receipts(self, id: Uuid, cursor: String) -> Result<(), String> {
        let mut path = format!("/orders/{id}/payments");
        with_cursor(&mut path, Some(&cursor));
        let page: PaymentList = read(self.work, &path).await?;
        self.details.try_update(|details| {
            if let Some(details) = details {
                details.receipts.items.extend(page.items);
                details.receipts.next_cursor = page.next_cursor;
            }
        });
        Ok(())
    }

    async fn after_write(self, id: Uuid, message: &str) {
        if self.selected.try_get_untracked() != Some(Some(id)) {
            return;
        }
        if self.detail(id).await.is_ok() {
            self.work.message.try_set(message.into());
        } else {
            self.details.try_set(None);
            self.work
                .message
                .try_set(format!("{message}. Actualiza para consultar el pedido."));
        }
    }
}

fn stage_name(stage: &str) -> &str {
    match stage {
        "PENDING" => "Pendiente",
        "PREPARING" => "En preparación",
        "SHIPPED" => "Despachado",
        "DELIVERED" => "Entregado",
        _ => stage,
    }
}

pub(super) fn method_name(method: &str) -> &str {
    match method {
        "YAPE" => "Yape",
        "PLIN" => "Plin",
        "EFECTIVO" => "Efectivo",
        "TRANSFERENCIA" => "Transferencia",
        _ => method,
    }
}

fn stage_actions(status: &str, balance: i64) -> &'static [(&'static str, &'static str)] {
    if balance != 0 {
        return &[];
    }
    match status {
        "PENDING" => &[("PREPARING", "Preparar pedido")],
        "PREPARING" => &[
            ("SHIPPED", "Marcar despachado"),
            ("DELIVERED", "Marcar entregado"),
        ],
        "SHIPPED" => &[("DELIVERED", "Marcar entregado")],
        _ => &[],
    }
}

#[component]
pub(super) fn Orders(state: OrdersState, page: RwSignal<View>) -> impl IntoView {
    let work = state.work;
    Effect::new(move |_| {
        if page.get() == View::Orders {
            work.run(state.refresh());
        }
    });

    view! {
        <div class="sales-tools">
            <h2 id="orders-title">"Pedidos"</h2>
            <button class="secondary" type="button" disabled=move || work.busy.get()
                on:click=move |_| work.run(state.refresh())>"Actualizar pedidos"</button>
        </div>
        <div class="sales-columns">
            <section class="commerce-form" aria-label="Lista de pedidos">
                {move || state.list.with(|list| list.as_ref().map(|page| view! {
                    <p id="order-quota">{format!("{} de {} pedidos este mes",page.quota.used,page.quota.max_orders)}</p>
                }))}
                <Show when=move || state.list.with(|page| page.as_ref().is_some_and(|page| page.items.is_empty()))>
                    <p id="empty-orders">"Aún no hay pedidos confirmados."</p>
                </Show>
                <ul id="order-results" class="sales-rows">
                    {move || state.list.with(|page| page.iter().flat_map(|page| &page.items).map(|order| {
                        let id = order.id;
                        let code = order.id.simple().to_string()[..8].to_owned();
                        let channel = channel_name(&order.channel).to_owned();
                        let status = stage_name(&order.fulfillment_status).to_owned();
                        let total = price_text(order.total_minor);
                        let balance = price_text(order.balance_minor);
                        let date = lima_time(&order.created_at);
                        view! {
                            <li>
                                <strong>{format!("Pedido {code}")}</strong>
                                <p>{channel}" · "{status}" · "{date}</p>
                                <p>{total}" · Saldo "{balance}</p>
                                <button type="button" class="open-order secondary" aria-label=format!("Ver pedido {code}")
                                    disabled=move || work.busy.get()
                                    on:click=move |_| {
                                        state.select(id);
                                        work.run(state.detail(id));
                                    }>"Ver pedido"</button>
                            </li>
                        }
                    }).collect_view())}
                </ul>
                <Show when=move || state.list.with(|page| page.as_ref().is_some_and(|page| page.next_cursor.is_some()))>
                    <button type="button" class="secondary" disabled=move || work.busy.get()
                        on:click=move |_| work.run(state.list(state.order_page()))>"Ver más pedidos"</button>
                </Show>
            </section>
            <OrderDetail state />
        </div>
    }
}

#[component]
fn OrderDetail(state: OrdersState) -> impl IntoView {
    let work = state.work;
    let amount = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let method = RwSignal::new("YAPE".to_string());
    let payment = Intent::new();
    let fulfillment = Intent::new();
    let heading = NodeRef::<leptos::html::H3>::new();
    Effect::new(move |_| {
        state.selected.track();
        amount.set(String::new());
        reference.set(String::new());
    });
    Effect::new(move |_| {
        if let Some(heading) = heading.get() {
            let _ = heading.focus();
        }
    });

    let record = move |event: web_sys::SubmitEvent| {
        event.prevent_default();
        let Some((id, balance)) = state.details.with_untracked(|data| {
            data.as_ref()
                .map(|data| (data.sale.order.id, data.sale.order.balance_minor))
        }) else {
            return;
        };
        let Some(cents) =
            parse_price(&amount.get_untracked()).filter(|cents| *cents > 0 && *cents <= balance)
        else {
            work.message
                .set("Ingresa un importe mayor que cero y dentro del saldo pendiente.".into());
            return;
        };
        let method = method.get_untracked();
        let value = reference.get_untracked();
        let value = value.trim();
        let note = (!value.is_empty()).then(|| value.to_owned());
        work.run(async move {
            let _: PaymentReceiptResponse = payment
                .send(
                    work,
                    &format!("/orders/{id}/payments"),
                    RecordPaymentRequest {
                        method,
                        amount_minor: cents,
                        reference: note,
                    },
                )
                .await?;
            amount.try_set(String::new());
            reference.try_set(String::new());
            state.after_write(id, "Cobro manual registrado").await;
            Ok(())
        });
    };

    view! {
        <Show when=move || state.details.with(Option::is_some)>
            <section id="order-detail" class="commerce-form">
                <h3 tabindex="-1" node_ref=heading>"Detalle del pedido"</h3>
                {move || state.details.with(|data| data.as_ref().map(|data| {
                    let order = &data.sale.order;
                    let id = order.id;
                    let datetime = lima_time(&order.created_at);
                    view! {
                        <p class="notice"><code>{id.to_string()}</code></p>
                        <p>{channel_name(&order.channel).to_owned()}" · "{datetime}</p>
                        <dl class="stock-facts">
                            <div><dt>"Total"</dt><dd>{price_text(order.total_minor)}</dd></div>
                            <div><dt>"Cobrado"</dt><dd>{price_text(order.net_paid_minor)}</dd></div>
                            <div><dt>"Saldo pendiente"</dt><dd id="order-balance">{price_text(order.balance_minor)}</dd></div>
                        </dl>
                        <ul class="sales-rows">
                            {data.sale.items.iter().map(|line| view! {
                                <li><strong>{line.name_snapshot.clone()}</strong><p>{line.sku_snapshot.clone()}" · "{line.qty}" × "{price_text(line.unit_price_minor)}</p></li>
                            }).collect_view()}
                        </ul>
                    }
                }))}
                <h4>"Cobros manuales"</h4>
                <Show when=move || state.details.with(|data| data.as_ref().is_some_and(|data| data.sale.order.balance_minor>0))>
                    <form on:submit=record>
                        <fieldset disabled=move || work.busy.get()>
                            <label for="payment-amount">"Importe en soles"</label>
                            <input id="payment-amount" inputmode="decimal" required maxlength="20"
                                prop:value=move || amount.get() on:input=move |ev| amount.set(event_target_value(&ev))/>
                            <label for="payment-method">"Método"</label>
                            <select id="payment-method" prop:value=move || method.get()
                                on:change=move |ev| method.set(event_target_value(&ev))>
                                <option value="YAPE">"Yape"</option><option value="PLIN">"Plin"</option>
                                <option value="TRANSFERENCIA">"Transferencia"</option><option value="EFECTIVO">"Efectivo"</option>
                            </select>
                            <label for="payment-reference">"Referencia (opcional)"</label>
                            <input id="payment-reference" maxlength="120" prop:value=move || reference.get()
                                aria-describedby="payment-reference-notice"
                                on:input=move |ev| reference.set(event_target_value(&ev))/>
                            <p id="payment-reference-notice" class="notice">{PAYMENT_REFERENCE_GUIDANCE}</p>
                            <button id="save-payment">"Registrar cobro manual"</button>
                        </fieldset>
                    </form>
                </Show>
                <Show when=move || state.details.with(|data| data.as_ref().is_some_and(|data| data.receipts.items.is_empty()))>
                    <p>"Aún no hay cobros registrados."</p>
                </Show>
                <ul id="payment-results" class="sales-rows">
                    {move || state.details.with(|data| data.iter().flat_map(|data| &data.receipts.items).map(|receipt| {
                        let reference = receipt.reference.clone();
                        view! {
                            <li>
                                <strong>{price_text(receipt.amount_minor)}" · "{method_name(&receipt.method).to_owned()}</strong>
                                <p>{lima_time(&receipt.created_at)}" · Saldo tras el cobro "{price_text(receipt.balance_after_minor)}</p>
                                {reference.map(|reference| view! { <p>{reference}</p> })}
                            </li>
                        }
                    }).collect_view())}
                </ul>
                <Show when=move || state.details.with(|data| data.as_ref().is_some_and(|data| data.receipts.next_cursor.is_some()))>
                    <button type="button" class="secondary" disabled=move || work.busy.get()
                        on:click=move |_| {
                            if let Some((id,cursor))=state.details.with_untracked(|data| {
                                let data=data.as_ref()?;
                                Some((data.sale.order.id,data.receipts.next_cursor.clone()?))
                            }) {
                                work.run(state.more_receipts(id,cursor));
                            }
                        }>"Ver más cobros"</button>
                </Show>
                <h4>"Despacho"</h4>
                {move || state.details.with(|data| data.as_ref().map(|data| {
                    let order = &data.sale.order;
                    let id = order.id;
                    let status = stage_name(&order.fulfillment_status).to_owned();
                    let allowed = stage_actions(&order.fulfillment_status,order.balance_minor).iter().map(|&(next, title)| view! {
                        <button type="button" class="secondary" data-stage=next
                            disabled=move || work.busy.get()
                            on:click=move |_| work.run(async move {
                                let _: FulfillmentEventResponse = fulfillment.send(
                                    work,
                                    &format!("/orders/{id}/fulfillment"),
                                    ChangeFulfillmentRequest { status: next.into() },
                                ).await?;
                                state.after_write(id,"Etapa actualizada").await;
                                Ok(())
                            })>{title}</button>
                    }).collect_view();
                    view! {
                        <p id="order-stage"><strong>{status}</strong></p>
                        {(order.balance_minor>0).then(|| view! { <p id="fulfillment-blocked">"Registra el saldo pendiente para avanzar el despacho."</p> })}
                        <div class="commerce-actions">{allowed}</div>
                    }
                }))}
                <ol id="fulfillment-history" class="sales-rows">
                    {move || state.details.with(|data| data.iter().flat_map(|data| &data.history.items).map(|event| view! {
                        <li>{stage_name(&event.to_status).to_owned()}" · "{lima_time(&event.created_at)}</li>
                    }).collect_view())}
                </ol>
            </section>
        </Show>
    }
}
