use super::*;
use liveventas_contracts::{
    catalog::{CustomerList, CustomerResponse, VariantList, VariantResponse},
    reservations::{CreateOrderRequest, OrderIntentKind, ReservationResponse},
    sales::{ConfirmSaleRequest, SaleLineRequest, SaleResponse},
};
const MAX_LINES: usize = 20;

#[derive(Clone)]
enum CheckoutResult {
    Sale {
        id: Uuid,
        total: i64,
    },
    Reservation {
        id: Uuid,
        total: i64,
        expires_at: String,
    },
}

struct Search<T> {
    query: RwSignal<String>,
    submitted: RwSignal<String>,
    matches: RwSignal<Option<Matches<T>>>,
}

struct Matches<T> {
    items: Vec<T>,
    next: Option<String>,
}
impl<T> Clone for Search<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Search<T> {}

impl<T: Send + Sync + 'static> Search<T> {
    fn new() -> Self {
        Self {
            query: RwSignal::new(String::new()),
            submitted: RwSignal::new(String::new()),
            matches: RwSignal::new(None),
        }
    }

    fn begin(self) {
        self.submitted.set(self.query.get_untracked());
        self.matches.set(None);
    }

    fn path(self, endpoint: &str, more: bool) -> String {
        let mut path = format!(
            "{endpoint}?q={}",
            query_value(&self.submitted.get_untracked())
        );
        if more {
            self.matches.with_untracked(|page| {
                with_cursor(
                    &mut path,
                    page.as_ref().and_then(|page| page.next.as_deref()),
                );
            });
        }
        path
    }

    fn update(self, items: Vec<T>, next: Option<String>, more: bool) {
        self.matches.try_update(|matches| {
            if let Some(page) = matches.as_mut().filter(|_| more) {
                page.items.extend(items);
                page.next = next;
            } else {
                *matches = Some(Matches { items, next });
            }
        });
    }

    fn empty(self) -> bool {
        self.matches
            .with(|page| page.as_ref().is_some_and(|page| page.items.is_empty()))
    }

    fn has_more(self) -> bool {
        self.matches
            .with(|page| page.as_ref().is_some_and(|page| page.next.is_some()))
    }
}

async fn find_customers(
    work: Workspace,
    search: Search<CustomerResponse>,
    more: bool,
) -> Result<(), String> {
    let result: CustomerList = read(work, &search.path("/customers", more)).await?;
    search.update(result.items, result.next_cursor, more);
    Ok(())
}

async fn find_variants(
    work: Workspace,
    search: Search<VariantResponse>,
    more: bool,
) -> Result<(), String> {
    let result: VariantList = read(work, &search.path("/variants", more)).await?;
    search.update(result.items, result.next_cursor, more);
    Ok(())
}

#[derive(Clone)]
struct CartLine {
    id: Uuid,
    sku: String,
    label: String,
    price: i64,
    qty: String,
}

fn quantity(value: &str) -> Option<i64> {
    value.parse().ok().filter(|qty| *qty > 0)
}

fn estimate(lines: &[CartLine]) -> Option<i64> {
    lines.iter().try_fold(0_i64, |total, line| {
        total.checked_add(line.price.checked_mul(quantity(&line.qty)?)?)
    })
}

#[component]
pub(super) fn Checkout(
    work: Workspace,
    page: RwSignal<View>,
    active_live: RwSignal<Option<LiveChoice>>,
    orders: OrdersState,
    reservations: ReservationsState,
) -> impl IntoView {
    let customers: Search<CustomerResponse> = Search::new();
    let variants: Search<VariantResponse> = Search::new();
    let buyer = RwSignal::new(None::<(Uuid, String)>);
    let cart = RwSignal::new(Vec::<CartLine>::new());
    let completed = RwSignal::new(None::<CheckoutResult>);
    let intent = Intent::new();
    let closed_live =
        move || active_live.with(|choice| choice.as_ref().is_some_and(|choice| choice.closed));

    let confirm = move |event: web_sys::SubmitEvent| {
        event.prevent_default();
        let reserve = event
            .submitter()
            .is_some_and(|button| button.id() == "create-reservation");
        let Some(customer_id) = buyer.with_untracked(|value| value.as_ref().map(|(id, _)| *id))
        else {
            work.message
                .set("Selecciona un cliente para continuar.".into());
            return;
        };
        let items = cart.with_untracked(|lines| {
            lines
                .iter()
                .map(|line| {
                    Some(SaleLineRequest {
                        variant_id: line.id,
                        qty: quantity(&line.qty)?,
                    })
                })
                .collect::<Option<Vec<_>>>()
        });
        let Some(items) = items.filter(|items| !items.is_empty()) else {
            work.message
                .set("Ingresa una cantidad entera mayor que cero para cada variante.".into());
            return;
        };
        let live_session_id =
            active_live.with_untracked(|live| live.as_ref().map(|choice| choice.id));
        work.run(async move {
            let result = if reserve {
                let reservation: ReservationResponse = intent
                    .send(
                        work,
                        "/orders",
                        CreateOrderRequest {
                            kind: OrderIntentKind::Reservation,
                            customer_id,
                            live_session_id,
                            items,
                        },
                    )
                    .await?;
                work.message.try_set("Reserva creada.".into());
                CheckoutResult::Reservation {
                    id: reservation.order.order.id,
                    total: reservation.order.order.total_minor,
                    expires_at: reservation.order.expires_at,
                }
            } else {
                let sale: SaleResponse = intent
                    .send(
                        work,
                        "/orders",
                        ConfirmSaleRequest {
                            customer_id,
                            live_session_id,
                            items,
                        },
                    )
                    .await?;
                work.message.try_set("Venta confirmada.".into());
                CheckoutResult::Sale {
                    id: sale.order.id,
                    total: sale.order.total_minor,
                }
            };
            completed.try_set(Some(result));
            cart.try_set(Vec::new());
            buyer.try_set(None);
            variants.matches.try_set(None);
            customers.matches.try_set(None);
            Ok(())
        });
    };

    view! {
        <h2 id="checkout-title">"Nueva venta o reserva"</h2>
        <div class="sales-context">
            <p id="sale-origin">{move || active_live.with(|live| live.as_ref().map_or_else(
                || "Venta manual".into(), |live| format!("Transmisión · {}", live.label)))}</p>
            <Show when=closed_live><p>"Esta transmisión cerró. Elige otra o cambia a venta manual."</p></Show>
            <div class="commerce-actions">
                <button class="secondary" type="button" disabled=move || work.busy.get()
                    on:click=move |_| page.set(View::Lives)>"Elegir transmisión"</button>
                <Show when=move || active_live.with(Option::is_some)>
                    <button id="sale-use-manual" class="secondary" type="button" disabled=move || work.busy.get()
                        on:click=move |_| active_live.set(None)>"Cambiar a venta manual"</button>
                </Show>
            </div>
        </div>
        {move || completed.get().map(|result| match result {
            CheckoutResult::Sale { id, total } => view! {
                <div id="sale-confirmed" class="sales-success">
                    <p>"Venta confirmada por "<strong>{price_text(total)}</strong></p>
                    <button id="open-confirmed-order" class="secondary" type="button"
                        disabled=move || work.busy.get()
                        on:click=move |_| { orders.select(id); page.set(View::Orders); }>
                        "Ver pedido confirmado"
                    </button>
                </div>
            }.into_any(),
            CheckoutResult::Reservation { id, total, expires_at } => view! {
                <div id="reservation-created" class="sales-success">
                    <p>"Reserva creada por "<strong>{price_text(total)}</strong></p>
                    <p>"Vence el "{lima_time(&expires_at)}</p>
                    <button id="open-created-reservation" class="secondary" type="button"
                        disabled=move || work.busy.get()
                        on:click=move |_| { reservations.open_created(id); page.set(View::Reservations); }>
                        "Ver reserva y registrar abono"
                    </button>
                </div>
            }.into_any(),
        })}
        <div class="sales-columns">
            <section class="commerce-form">
                <h3>"Cliente"</h3>
                {move || buyer.with(|value| value.as_ref().map(|(_, label)| view! {
                    <p id="sale-buyer"><strong>"Cliente seleccionado"</strong>" · "{label.clone()}</p>
                }))}
                <form on:submit=move |ev| {
                    ev.prevent_default();
                    customers.begin();
                    work.run(find_customers(work, customers, false));
                }>
                    <label for="sale-customer-query">"Buscar por alias"</label>
                    <div class="sales-search">
                        <input id="sale-customer-query" type="search" maxlength="120"
                            disabled=move || work.busy.get()
                            on:input=move |ev| customers.query.set(event_target_value(&ev))/>
                        <button id="sale-search-customers" class="secondary" disabled=move || work.busy.get()>"Buscar"</button>
                    </div>
                </form>
                <Show when=move || customers.empty()><p>"No encontramos clientes con ese alias."</p></Show>
                <ul id="sale-customer-results" class="sales-rows">
                    {move || customers.matches.with(|matches| matches.iter().flat_map(|page| &page.items).map(|customer| {
                        let id = customer.id;
                        let alias = customer.handle.clone();
                        let accessible = format!("Seleccionar a {alias}");
                        let name = format!("{alias} · {}", channel_name(&customer.channel));
                        view! {
                            <li>
                                <p>{name}</p>
                                <button type="button" class="pick-buyer secondary" aria-label=accessible
                                    disabled=move || work.busy.get()
                                    on:click=move |_| { buyer.set(Some((id, alias.clone()))); completed.set(None); }>
                                    "Seleccionar"
                                </button>
                            </li>
                        }
                    }).collect_view())}
                </ul>
                <Show when=move || customers.has_more()>
                    <button class="secondary" type="button" disabled=move || work.busy.get()
                        on:click=move |_| work.run(find_customers(work, customers, true))>"Ver más clientes"</button>
                </Show>
                <a href=format!("/tiendas/{}/clientes",work.tenant)>"Gestionar clientes"</a>
            </section>
            <section class="commerce-form">
                <h3>"Variantes"</h3>
                <form on:submit=move |ev| {
                    ev.prevent_default();
                    variants.begin();
                    work.run(find_variants(work, variants, false));
                }>
                    <label for="sale-variant-query">"Buscar por producto o SKU"</label>
                    <div class="sales-search">
                        <input id="sale-variant-query" type="search" maxlength="120"
                            disabled=move || work.busy.get()
                            on:input=move |ev| variants.query.set(event_target_value(&ev))/>
                        <button id="sale-search-variants" class="secondary" disabled=move || work.busy.get()>"Buscar"</button>
                    </div>
                </form>
                <Show when=move || variants.empty()><p>"No encontramos variantes activas."</p></Show>
                <ul id="sale-variant-results" class="sales-rows">
                    {move || variants.matches.with(|matches| matches.iter().flat_map(|page| &page.items).map(|variant| {
                        let id = variant.id;
                        let stock = variant.available;
                        let name = format!("{} · {} · {}", variant.product_name, variant.size, variant.color);
                        let sku = variant.sku.clone();
                        let price = variant.price_minor;
                        let chosen = move || cart.with(|lines| lines.iter().any(|line| line.id==id));
                        let item = CartLine { id, sku: sku.clone(), label: name.clone(), price, qty: "1".into() };
                        view! {
                            <li>
                                <strong>{name}</strong>
                                <p>{sku.clone()}" · "{price_text(price)}" · "{stock}" disponibles"</p>
                                <button type="button" class="pick-variant secondary"
                                    aria-label=format!("Agregar {sku} al carrito")
                                    disabled=move || work.busy.get() || stock==0 || chosen() || cart.with(|lines| lines.len()>=MAX_LINES)
                                    on:click=move |_| {
                                        cart.update(|lines| lines.push(item.clone()));
                                        completed.set(None);
                                    }>
                                    {move || if chosen() { "En el carrito" } else if stock==0 { "Sin stock" } else { "Agregar" }}
                                </button>
                            </li>
                        }
                    }).collect_view())}
                </ul>
                <Show when=move || variants.has_more()>
                    <button class="secondary" type="button" disabled=move || work.busy.get()
                        on:click=move |_| work.run(find_variants(work, variants, true))>"Ver más variantes"</button>
                </Show>
            </section>
        </div>
        <section id="sale-cart" class="commerce-form">
            <h3>"Carrito"</h3>
            <Show when=move || cart.with(Vec::is_empty)><p>"Agrega una variante para comenzar."</p></Show>
            <form on:submit=confirm>
                <fieldset disabled=move || work.busy.get()>
                    <ul class="sales-rows">
                        <For each=move || cart.get() key=|line|line.id children=move |line| {
                            let id = line.id;
                            let input_id = format!("sale-qty-{id}");
                            view! {
                                <li class="sale-cart-line">
                                    <div><strong>{line.label}</strong><p>{line.sku.clone()}" · "{price_text(line.price)}</p></div>
                                    <div class="sale-quantity">
                                        <label for=input_id.clone()>{format!("Cantidad de {}",line.sku)}</label>
                                        <input class="sale-qty" id=input_id required inputmode="numeric" pattern="[0-9]+"
                                            maxlength="19" prop:value=move || cart.with(|items| items.iter().find(|row| row.id==id)
                                                .map(|row| row.qty.clone()).unwrap_or_default())
                                            on:input=move |ev| cart.update(|items| {
                                                if let Some(row) = items.iter_mut().find(|row| row.id==id) {
                                                    row.qty = event_target_value(&ev);
                                                }
                                            })/>
                                    </div>
                                    <button class="secondary" type="button" aria-label=format!("Quitar {}",line.sku)
                                        on:click=move |_| cart.update(|items| items.retain(|row| row.id!=id))>"Quitar"</button>
                                </li>
                            }
                        } />
                    </ul>
                    <p id="sale-estimate">"Total estimado "<strong>{move || cart.with(|lines| estimate(lines)
                        .map(price_text).unwrap_or_else(|| "Revisa las cantidades".into()))}</strong></p>
                    <div class="commerce-actions">
                        <button id="confirm-sale" disabled=move || buyer.with(Option::is_none) || cart.with(Vec::is_empty) || closed_live()>
                            "Confirmar venta"
                        </button>
                        <button id="create-reservation" class="secondary" disabled=move || buyer.with(Option::is_none) || cart.with(Vec::is_empty) || closed_live()>
                            "Crear reserva"
                        </button>
                    </div>
                </fieldset>
            </form>
        </section>
    }
}
