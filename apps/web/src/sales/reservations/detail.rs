use super::*;
use crate::sales::orders::method_name;
use crate::sales::PAYMENT_REFERENCE_GUIDANCE;
use liveventas_contracts::{
    reservations::{
        CancelReservationRequest, ConfirmReservationRequest, RefundReceiptResponse,
        ReservationPaymentRequest,
    },
    sales::{OrderResponse, PaymentReceiptResponse, RecordPaymentRequest},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Actions {
    deposit: bool,
    refund: bool,
    confirm: bool,
    cancel: bool,
}

fn actions(status: &str, paid: i64, balance: i64, owner: bool) -> Actions {
    match status {
        "HELD" => Actions {
            deposit: balance > 0,
            confirm: balance == 0,
            cancel: paid == 0 || owner,
            refund: false,
        },
        "REVIEW_REQUIRED" if owner => Actions {
            deposit: balance > 0,
            confirm: balance == 0,
            cancel: paid == 0,
            refund: paid > 0,
        },
        _ => Actions::default(),
    }
}

impl ReservationsState {
    fn read_order<T>(self, project: impl FnOnce(&OrderResponse) -> T) -> Option<T> {
        self.detail.with_untracked(|data| {
            data.as_ref()
                .map(|data| project(&data.reservation.order.order))
        })
    }

    fn allowed(self, owner: bool) -> Actions {
        self.detail.with(|data| {
            data.as_ref().map_or_else(Actions::default, |data| {
                let order = &data.reservation.order.order;
                actions(
                    &order.commercial_status,
                    order.net_paid_minor,
                    order.balance_minor,
                    owner,
                )
            })
        })
    }

    async fn more_entries(self, kind: CashKind, id: Uuid, cursor: String) -> Result<(), String> {
        let mut path = format!("/orders/{id}/{}", kind.endpoint());
        with_cursor(&mut path, Some(&cursor));
        match kind {
            CashKind::Deposit => {
                let next: PaymentList = read(self.work, &path).await?;
                self.detail.try_update(|data| {
                    if let Some(data) = data
                        .as_mut()
                        .filter(|data| data.reservation.order.order.id == id)
                    {
                        data.receipts.items.extend(next.items);
                        data.receipts.next_cursor = next.next_cursor;
                    }
                });
            }
            CashKind::Refund => {
                let next: RefundList = read(self.work, &path).await?;
                self.detail.try_update(|data| {
                    if let Some(data) = data
                        .as_mut()
                        .filter(|data| data.reservation.order.order.id == id)
                    {
                        data.refunds.items.extend(next.items);
                        data.refunds.next_cursor = next.next_cursor;
                    }
                });
            }
        }
        Ok(())
    }
}

#[component]
pub(super) fn ReservationDetail(
    state: ReservationsState,
    page: RwSignal<View>,
    orders: OrdersState,
    owner: bool,
) -> impl IntoView {
    let work = state.work;
    let heading = NodeRef::<leptos::html::H3>::new();
    let allowed = Memo::new(move |_| state.allowed(owner));
    let confirm = Intent::new();
    Effect::new(move |_| {
        if let Some(heading) = heading.get() {
            let _ = heading.focus();
        }
    });
    view! {
        <Show when=move || state.detail.with(Option::is_some)>
            <section id="reservation-detail" class="commerce-form" aria-labelledby="reservation-detail-title">
                <h3 id="reservation-detail-title" tabindex="-1" node_ref=heading>"Detalle de la reserva"</h3>
                {move || state.detail.with(|data| data.as_ref().map(|data| {
                    let reservation = &data.reservation.order;
                    let order = &reservation.order;
                    let id = order.id;
                    let code = id.simple().to_string()[..8].to_owned();
                    let status = status_label(&order.commercial_status).to_owned();
                    let deadline = lima_time(&reservation.expires_at);
                    let review = order.commercial_status == "REVIEW_REQUIRED";
                    let paid = order.net_paid_minor > 0;
                    view! {
                        <p id="reservation-status"><strong>{status}</strong>" · Reserva "{code}</p>
                        <p id="reservation-deadline">"Vencimiento · "{deadline}" (Lima)"</p>
                        {reservation.confirmed_at.as_deref().map(|confirmed| view! {
                            <p>"Confirmada el "{lima_time(confirmed)}</p>
                        })}
                        {review.then(|| view! {
                            <p class="reservation-warning" id="reservation-review">
                                {if paid {
                                    "La reserva está en revisión y conserva el stock. OWNER debe completar el saldo y confirmar, o registrar las devoluciones efectuadas."
                                } else {
                                    "La reserva está en revisión y conserva el stock. OWNER puede cancelarla ahora que el neto es cero."
                                }}
                            </p>
                        })}
                        <dl class="stock-facts">
                            <div><dt>"Total"</dt><dd>{price_text(order.total_minor)}</dd></div>
                            <div><dt>"Abonado neto"</dt><dd id="reservation-paid">{price_text(order.net_paid_minor)}</dd></div>
                            <div><dt>"Saldo pendiente"</dt><dd id="reservation-balance">{price_text(order.balance_minor)}</dd></div>
                        </dl>
                        <ul class="sales-rows" aria-label="Prendas reservadas">
                            {data.reservation.items.iter().map(|line| view! {
                                <li><strong>{line.name_snapshot.clone()}</strong>
                                    <p>{line.sku_snapshot.clone()}" · "{line.qty}" × "{price_text(line.unit_price_minor)}</p>
                                </li>
                            }).collect_view()}
                        </ul>
                        {(order.commercial_status == "CONFIRMED").then(|| view! {
                            <button id="reservation-open-order" type="button" class="secondary"
                                disabled=move || work.busy.get() on:click=move |_| {
                                    orders.select(id); page.set(View::Orders);
                                }>"Ver pedido para despacho"</button>
                        })}
                    }
                }))}
                <Show when=move || allowed.get().deposit>
                    <CashForm state kind=CashKind::Deposit owner />
                </Show>
                <Show when=move || allowed.get().refund>
                    <CashForm state kind=CashKind::Refund owner />
                </Show>
                <Show when=move || allowed.get().confirm>
                    <button type="button" id="confirm-reservation" disabled=move || work.busy.get()
                        on:click=move |_| {
                            if let Some(id) = state.read_order(|order| order.id) {
                                work.run(async move {
                                    let outcome = confirm.send::<ReservationResponse>(
                                        work, &format!("/orders/{id}/confirm"), ConfirmReservationRequest {},
                                    ).await.map(|_| ());
                                    state.after_write(id, outcome, "Reserva confirmada.").await
                                });
                            }
                        }>"Confirmar reserva"</button>
                </Show>
                <Show when=move || allowed.get().cancel>
                    <CancelForm state />
                </Show>
                <CashHistory state kind=CashKind::Deposit />
                <CashHistory state kind=CashKind::Refund />
            </section>
        </Show>
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CashKind {
    Deposit,
    Refund,
}

impl CashKind {
    fn endpoint(self) -> &'static str {
        match self {
            Self::Deposit => "payments",
            Self::Refund => "refunds",
        }
    }
}

#[component]
fn CashForm(state: ReservationsState, kind: CashKind, owner: bool) -> impl IntoView {
    let work = state.work;
    let intent = Intent::new();
    let amount = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let method = RwSignal::new("YAPE".to_owned());
    let accepted = RwSignal::new(false);
    let refund = kind == CashKind::Refund;
    let (amount_id, method_id, reference_id, submit_id) = if refund {
        (
            "refund-amount",
            "refund-method",
            "refund-reference",
            "save-refund",
        )
    } else {
        (
            "deposit-amount",
            "deposit-method",
            "deposit-reference",
            "save-deposit",
        )
    };
    let save = move |event: web_sys::SubmitEvent| {
        event.prevent_default();
        let Some((id, limit, review, allowed)) = state.read_order(|order| {
            let status = &order.commercial_status;
            (
                order.id,
                if refund {
                    order.net_paid_minor
                } else {
                    order.balance_minor
                },
                status == "REVIEW_REQUIRED",
                actions(status, order.net_paid_minor, order.balance_minor, owner),
            )
        }) else {
            return;
        };
        if (refund && (!allowed.refund || !accepted.get_untracked()))
            || (!refund && !allowed.deposit)
        {
            return;
        }
        let Some(cents) =
            parse_price(&amount.get_untracked()).filter(|cents| *cents > 0 && *cents <= limit)
        else {
            work.message.set(if refund {
                "Ingresa un importe mayor que cero y dentro del abono neto.".into()
            } else {
                "Ingresa un importe mayor que cero y dentro del saldo pendiente.".into()
            });
            return;
        };
        let selected_method = method.get_untracked();
        let note = reference.get_untracked();
        let note = (!note.trim().is_empty()).then(|| note.trim().to_owned());
        work.run(async move {
            let path = format!("/orders/{id}/{}", kind.endpoint());
            let outcome = if refund {
                intent
                    .send::<RefundReceiptResponse>(
                        work,
                        &path,
                        RecordPaymentRequest {
                            method: selected_method,
                            amount_minor: cents,
                            reference: note,
                        },
                    )
                    .await
                    .map(|_| ())
            } else {
                intent
                    .send::<PaymentReceiptResponse>(
                        work,
                        &path,
                        ReservationPaymentRequest {
                            method: selected_method,
                            amount_minor: cents,
                            reference: note,
                            review_resolution: review,
                        },
                    )
                    .await
                    .map(|_| ())
            };
            if outcome.is_ok() {
                amount.try_set(String::new());
                reference.try_set(String::new());
                accepted.try_set(false);
            }
            let message = if refund {
                "Devolución externa registrada."
            } else {
                "Abono manual registrado."
            };
            state.after_write(id, outcome, message).await
        });
    };
    view! {
        <form class="reservation-operation" on:submit=save>
            <fieldset disabled=move || work.busy.get()>
                <legend>{if refund { "Registrar devolución externa" } else { "Registrar abono manual" }}</legend>
                <label for=amount_id>"Importe en soles"</label>
                <input id=amount_id inputmode="decimal" required maxlength="20"
                    prop:value=move || amount.get() on:input=move |ev| {
                        amount.set(event_target_value(&ev)); accepted.set(false);
                    } />
                <label for=method_id>"Método"</label>
                <select id=method_id prop:value=move || method.get()
                    on:change=move |ev| { method.set(event_target_value(&ev)); accepted.set(false); }>
                    <option value="YAPE">"Yape"</option><option value="PLIN">"Plin"</option>
                    <option value="TRANSFERENCIA">"Transferencia"</option><option value="EFECTIVO">"Efectivo"</option>
                </select>
                <label for=reference_id>"Referencia (opcional)"</label>
                <input id=reference_id maxlength="120" prop:value=move || reference.get()
                    aria-describedby=format!("{reference_id}-notice")
                    on:input=move |ev| { reference.set(event_target_value(&ev)); accepted.set(false); } />
                <p id=format!("{reference_id}-notice") class="notice">{PAYMENT_REFERENCE_GUIDANCE}</p>
                {refund.then(|| view! {
                    <label for="accept-external-refund" class="check">
                        <input id="accept-external-refund" type="checkbox" required
                            prop:checked=move || accepted.get()
                            on:change=move |event| accepted.set(event_target_checked(&event)) />
                        "Confirmo que ya devolví este importe por fuera de LiveVentas."
                    </label>
                })}
                <button id=submit_id disabled=move || refund && !accepted.get()>
                    {move || if refund {
                        "Registrar devolución"
                    } else if state.detail.with(|data| data.as_ref().is_some_and(|data|
                        data.reservation.order.order.commercial_status == "REVIEW_REQUIRED"))
                    {
                        "Registrar abono para resolver revisión"
                    } else {
                        "Registrar abono"
                    }}
                </button>
            </fieldset>
        </form>
    }
}

#[component]
fn CancelForm(state: ReservationsState) -> impl IntoView {
    let work = state.work;
    let reason = RwSignal::new(String::new());
    let accepted = RwSignal::new(false);
    let intent = Intent::new();
    let paid = move || {
        state.detail.with(|data| {
            data.as_ref()
                .is_some_and(|data| data.reservation.order.order.net_paid_minor > 0)
        })
    };
    let cancel = move |event: web_sys::SubmitEvent| {
        event.prevent_default();
        if !accepted.get_untracked() {
            return;
        }
        let Some((id, has_funds)) = state.read_order(|order| (order.id, order.net_paid_minor > 0))
        else {
            return;
        };
        let value = reason.get_untracked();
        let value = value.trim().to_owned();
        if value.is_empty() {
            work.message.set("Indica el motivo de cancelación.".into());
            return;
        }
        work.run(async move {
            let result = intent
                .send::<ReservationResponse>(
                    work,
                    &format!("/orders/{id}/cancel"),
                    CancelReservationRequest { reason: value },
                )
                .await;
            if result.is_ok() {
                accepted.try_set(false);
                reason.try_set(String::new());
            }
            let message = if has_funds {
                "Solicitud de cancelación registrada. La reserva pasó a revisión."
            } else {
                "Reserva cancelada."
            };
            state.after_write(id, result.map(|_| ()), message).await
        });
    };
    view! {
        <form class="reservation-operation" on:submit=cancel>
            <fieldset disabled=move || work.busy.get()>
                <legend>{move || if paid() { "Solicitar cancelación" } else { "Cancelar reserva" }}</legend>
                <Show when=paid>
                    <p class="notice">"La reserva pasará a revisión y seguirá reteniendo las prendas."</p>
                </Show>
                <label for="reservation-cancel-reason">"Motivo de cancelación"</label>
                <input id="reservation-cancel-reason" maxlength="200" required
                    prop:value=move || reason.get() on:input=move |event| {
                        reason.set(event_target_value(&event)); accepted.set(false);
                    }/>
                <label for="accept-cancel-reservation" class="check">
                    <input id="accept-cancel-reservation" type="checkbox" required
                        prop:checked=move || accepted.get()
                        on:change=move |event| accepted.set(event_target_checked(&event)) />
                    "Confirmo la solicitud de cancelación."
                </label>
                <button id="cancel-reservation" class="secondary" disabled=move || !accepted.get()>
                    {move || if paid() { "Pasar a revisión" } else { "Cancelar reserva" }}
                </button>
            </fieldset>
        </form>
    }
}

#[component]
fn CashHistory(state: ReservationsState, kind: CashKind) -> impl IntoView {
    let work = state.work;
    let refund = kind == CashKind::Refund;
    let next = move || {
        state.detail.with(|data| {
            data.as_ref().and_then(|data| {
                let cursor = if refund {
                    &data.refunds.next_cursor
                } else {
                    &data.receipts.next_cursor
                };
                cursor
                    .clone()
                    .map(|cursor| (data.reservation.order.order.id, cursor))
            })
        })
    };
    view! {
        <h4>{if refund { "Devoluciones registradas" } else { "Abonos registrados" }}</h4>
        <Show when=move || state.detail.with(|data| data.as_ref().is_some_and(|data| {
            if refund { data.refunds.items.is_empty() } else { data.receipts.items.is_empty() }
        }))>
            <p>{if refund { "Aún no hay devoluciones." } else { "Aún no hay abonos." }}</p>
        </Show>
        <ul class="sales-rows" id=if refund { "reservation-refunds" } else { "reservation-receipts" }>
            {move || state.detail.with(|data| data.as_ref().map(|data| {
                let receipts = data.receipts.items.iter().filter(|_| !refund);
                let refunds = data.refunds.items.iter().filter(|_| refund).map(|entry| &entry.receipt);
                let entries = receipts.chain(refunds);
                entries.map(|entry| view! {
                    <li>
                        <strong>{price_text(entry.amount_minor)}" · "{method_name(&entry.method).to_owned()}</strong>
                        <p>{lima_time(&entry.created_at)}" · Saldo del asiento "{price_text(entry.balance_after_minor)}</p>
                        <p class="notice">
                            {if refund { "Registro interno de devolución externa." } else { "Recibo interno de abono manual. Sin validez bancaria." }}
                        </p>
                        {entry.reference.clone().map(|reference| view! { <p>{reference}</p> })}
                    </li>
                }).collect_view()
            }))}
        </ul>
        <Show when=move || next().is_some()>
            <button type="button" class="secondary" disabled=move || work.busy.get()
                on:click=move |_| {
                    if let Some((id, cursor)) = next() { work.run(state.more_entries(kind, id, cursor)); }
                }>{if refund { "Ver más devoluciones" } else { "Ver más abonos" }}</button>
        </Show>
    }
}

#[cfg(test)]
mod tests {
    use super::{actions, Actions};

    #[test]
    fn reservation_actions_follow_status_balance_and_role() {
        let held = actions("HELD", 0, 8000, false);
        assert!(held.deposit && held.cancel && !held.confirm && !held.refund);
        assert!(!actions("HELD", 2000, 6000, false).cancel);
        assert!(actions("HELD", 2000, 6000, true).cancel);
        assert!(actions("HELD", 8000, 0, false).confirm);
        assert_eq!(
            actions("REVIEW_REQUIRED", 2000, 6000, false),
            Actions::default()
        );
        let review = actions("REVIEW_REQUIRED", 2000, 6000, true);
        assert!(review.deposit && review.refund && !review.confirm && !review.cancel);
        assert!(actions("REVIEW_REQUIRED", 8000, 0, true).confirm);
        assert!(actions("REVIEW_REQUIRED", 0, 8000, true).cancel);
        assert!(["EXPIRED", "CANCELLED", "CONFIRMED"]
            .iter()
            .all(|status| actions(status, 0, 0, true) == Actions::default()));
    }
}
