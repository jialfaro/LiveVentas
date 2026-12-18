use super::*;
use leptos::wasm_bindgen::JsCast;
use liveventas_contracts::sales::SalesDashboardResponse;
use wasm_bindgen_futures::JsFuture;

struct Download {
    url: String,
    filename: String,
    cursor: Option<String>,
    number: usize,
}
impl Drop for Download {
    fn drop(&mut self) {
        let _ = web_sys::Url::revoke_object_url(&self.url);
    }
}

#[derive(Clone, Copy)]
struct ReportState {
    work: Workspace,
    input_day: RwSignal<String>,
    report: RwSignal<Option<SalesDashboardResponse>>,
    download: RwSignal<Option<Download>>,
}

impl ReportState {
    async fn load(self) -> Result<(), String> {
        let day = self.input_day.get_untracked();
        let path = if day.is_empty() {
            "/dashboard".into()
        } else {
            format!("/dashboard?day={}", query_value(&day))
        };
        let report: SalesDashboardResponse = read(self.work, &path).await?;
        self.input_day.try_set(report.day.clone());
        self.report.try_set(Some(report));
        self.download.try_set(None);
        Ok(())
    }

    async fn export(self, more: bool) -> Result<(), String> {
        let day = self
            .report
            .with_untracked(|report| report.as_ref().map(|report| report.day.clone()))
            .ok_or("Consulta un día antes de exportar.")?;
        let mut path = format!(
            "/v1/tenants/{}/orders/export?day={}",
            self.work.tenant,
            query_value(&day)
        );
        let mut number = 1;
        if more {
            let Some((next, previous)) = self.download.with_untracked(|download| {
                let download = download.as_ref()?;
                Some((download.cursor.clone()?, download.number))
            }) else {
                return Ok(());
            };
            with_cursor(&mut path, Some(&next));
            number = previous + 1;
        }
        let response = self
            .work
            .client
            .fetch("GET", &path, None, None)
            .await
            .map_err(|error| error.message)?;
        if response.status() == 401 {
            return Err("La sesión venció. Inicia sesión para descargar el CSV.".into());
        }
        if !response.ok() {
            return Err("No se pudo preparar el CSV. Intenta nuevamente.".into());
        }
        let headers = response.headers();
        let mime = headers
            .get("Content-Type")
            .ok()
            .flatten()
            .unwrap_or_default();
        if !mime.starts_with("text/csv")
            || headers.get("X-Report-Day").ok().flatten().as_deref() != Some(day.as_str())
        {
            return Err("Respuesta inesperada al exportar el CSV.".into());
        }
        let cursor = headers
            .get("X-Next-Cursor")
            .map_err(|_| "No se pudo leer la página del CSV.")?;
        let blob: web_sys::Blob = JsFuture::from(response.blob().map_err(|_| "CSV no disponible")?)
            .await
            .map_err(|_| "CSV no disponible")?
            .dyn_into()
            .map_err(|_| "CSV no disponible")?;
        let url = web_sys::Url::create_object_url_with_blob(&blob)
            .map_err(|_| "No se pudo preparar la descarga")?;

        self.download.try_set(Some(Download {
            url,
            filename: format!("pedidos-{day}-p{number}.csv"),
            cursor,
            number,
        }));
        self.work
            .message
            .try_set("CSV listo para descargar.".into());
        Ok(())
    }
}

#[component]
pub(super) fn Reports(work: Workspace, page: RwSignal<View>) -> impl IntoView {
    let state = ReportState {
        work,
        input_day: RwSignal::new(String::new()),
        report: RwSignal::new(None),
        download: RwSignal::new(None),
    };
    Effect::new(move |_| {
        if page.get() == View::Reports {
            work.run(state.load());
        }
    });

    view! {
        <h2 id="dashboard-title">"Resumen diario"</h2>
        <form class="sales-date" on:submit=move |event| {
            event.prevent_default();
            work.run(state.load());
        }>
            <label for="report-day">"Fecha (hora de Lima)"</label>
            <div class="sales-search">
                <input type="date" id="report-day" prop:value=move || state.input_day.get()
                    disabled=move || work.busy.get()
                    on:input=move |ev| state.input_day.set(event_target_value(&ev))/>
                <button id="load-dashboard" class="secondary" disabled=move || work.busy.get()>"Consultar"</button>
            </div>
        </form>
        {move || state.report.with(|report| report.as_ref().map(|report| {
            let day = report.day.clone();
            view! {
                <section class="commerce-form" id="sales-dashboard">
                    <h3>{day}</h3>
                    <dl class="sales-totals stock-facts">
                        <div><dt>"Ventas confirmadas"</dt><dd id="report-sales">{price_text(report.sales_minor)}</dd>
                            <dd class="notice">{format!("{} {}", report.confirmed_orders,
                                if report.confirmed_orders==1 { "pedido" } else { "pedidos" })}</dd></div>
                        <div><dt>"Cobros registrados"</dt><dd id="report-collected">{price_text(report.collected_minor)}</dd>
                            <dd class="notice">{format!("{} {}", report.payment_entries,
                                if report.payment_entries==1 { "cobro" } else { "cobros" })}</dd></div>
                        <div><dt>"Pedidos pendientes"</dt><dd id="report-pending">{report.pending_orders}</dd></div>
                    </dl>
                    <p id="sales-csv-notice" class="notice">"El CSV incluye alias de compradores. Guárdalo en un lugar de acceso restringido a tu tienda."</p>
                    <button id="prepare-sales-csv" class="secondary" type="button" aria-describedby="sales-csv-notice"
                        disabled=move || work.busy.get()
                        on:click=move |_| work.run(state.export(false))>"Preparar CSV de pedidos"</button>
                </section>
            }
        }))}
        {move || state.download.with(|download| download.as_ref().map(|download| view! {
            <div class="commerce-actions">
                <a id="download-sales-csv" href=download.url.clone() download=download.filename.clone()
                    aria-describedby="sales-csv-notice" rel="noopener">"Descargar CSV · página "{download.number}</a>
                {download.cursor.is_some().then(|| view! {
                    <button class="secondary" type="button" disabled=move || work.busy.get()
                        on:click=move |_| work.run(state.export(true))>"Preparar siguiente página"</button>
                })}
            </div>
        }))}
    }
}
